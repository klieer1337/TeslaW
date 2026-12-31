mod interior;
use super::*;
use anyhow::ensure;
use glam::{Mat3, Mat4};

pub fn load_car(file: &Path, def: &Definition) -> Result<(Mesh, Mesh)> {
    let doc = gltf::Gltf::open(file)?;
    let blob = doc.blob.as_deref().context("Expected binary GLB")?;
    let (mut body, mut glass) = (Mesh::default(), Mesh::default());
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .context("Missing glTF scene")?;
    let mut stack: Vec<_> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    while let Some((node, parent)) = stack.pop() {
        let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        stack.extend(node.children().map(|n| (n, transform)));
        let Some(mesh) = node.mesh() else { continue };
        for prim in mesh.primitives() {
            ensure!(
                prim.mode() == gltf::mesh::Mode::Triangles,
                "Expected triangles"
            );
            let mat = prim.material();
            let name = mat.name().unwrap_or("");
            let kind = match name {
                "carpaint" => 1.,
                "glass" => 2.,
                "glassDark" => 3.,
                "innerLights" => 4.,
                "RedLight" => 5.,
                "Mirror" => 6.,
                "GlossyInterior" | "LightGrayInterior" | "interiorGray" | "BlackSuade" => 8.,
                "TireRubber" => 9.,
                _ => 0.,
            };
            let dst = if kind == 2. || kind == 3. {
                &mut glass
            } else {
                &mut body
            };
            let pbr = mat.pbr_metallic_roughness();
            let [r, g, b, _] = pbr.base_color_factor();
            // Satin alloy and dark rubber, in linear space. The source rim
            // roughness of 0.075 produces nearly white mirror-like spokes.
            let (rgb, roughness) = match name {
                "Tire_Rims" => ([0.33, 0.345, 0.36], 0.34),
                "TireRubber" => ([0.014, 0.015, 0.016], 0.79),
                _ => (
                    [r.max(0.008), g.max(0.008), b.max(0.008)],
                    pbr.roughness_factor().max(0.065),
                ),
            };
            let reader = prim.reader(|b| if b.index() == 0 { Some(blob) } else { None });
            let positions = reader.read_positions().context("Missing positions")?;
            let normals = reader.read_normals().context("Missing normals")?;
            ensure!(
                positions.len() == normals.len(),
                "Mismatched positions and normals"
            );
            let base = dst.vertices.len() as u32;
            let convert = Vec3::new(-1., 1., -1.);
            let normal_mat = Mat3::from_mat4(transform).inverse().transpose();
            let wheel_center = Vec3::from(def.steering_center);
            for (p, n) in positions.zip(normals) {
                let raw = transform.transform_point3(p.into());
                let p = (raw - Vec3::from(def.origin)) * convert * def.meters_per_unit;
                let n = (normal_mat * Vec3::from(n) * convert).normalize_or_zero();
                let mut bone = 0;
                if matches!(name, "TireRubber" | "Tire_Rims" | "Breaks") {
                    bone = 1
                        + usize::from(p.x > 0.)
                        + 2 * usize::from(p.z > 0.)
                        + 4 * usize::from(name == "Breaks");
                } else if matches!(name, "GlossyInterior" | "carBrand")
                    && (raw - wheel_center)
                        .abs()
                        .cmple(Vec3::new(0.76, 0.74, 0.286))
                        .all()
                {
                    bone = 9;
                }
                let display = kind == 6.
                    && raw.x.abs() < 0.7
                    && (3.45..3.7).contains(&raw.z)
                    && (0.75..1.37).contains(&raw.y);
                // Give the display laminate and mirror inserts a physical
                // stand-off from their housings. Do this before generating
                // the traffic LOD so all views use the same surface.
                let p = if display {
                    p + Vec3::new(0., 0.00026, 0.00070)
                } else if kind == 6. {
                    p + Vec3::Z * 0.00045
                } else {
                    p
                };
                dst.vertices.push(Vertex {
                    p: p.into(),
                    n: n.into(),
                    rgb,
                    props: [
                        roughness,
                        pbr.metallic_factor(),
                        if display { 7. } else { kind },
                        bone as f32,
                    ],
                    uv: if display {
                        [0.5 - raw.x / 1.362, (1.358 - raw.y) / 0.604]
                    } else {
                        [0.; 2]
                    },
                });
            }
            let indices: Vec<_> = reader
                .read_indices()
                .context("Expected indexed primitives")?
                .into_u32()
                .collect();
            let vertices = &mut dst.vertices[base as usize..];
            ensure!(indices.len().is_multiple_of(3), "Incomplete triangle");
            ensure!(
                indices.iter().all(|&i| (i as usize) < vertices.len()),
                "Vertex out of bounds"
            );
            interior::finish(name, vertices, &indices);
            if kind == 0. {
                interior::pedals(vertices, &indices);
            }
            dst.indices.extend(indices.into_iter().map(|i| base + i));
            if name == "GlossyInterior" {
                let center =
                    (wheel_center - Vec3::from(def.origin)) * convert * def.meters_per_unit;
                interior::close_column(dst, base as usize, center);
            }
        }
    }
    ensure!(
        !body.indices.is_empty() && !glass.indices.is_empty(),
        "Missing body or glass"
    );
    interior::panes(&mut glass.vertices, &glass.indices);
    // The source has a narrow rolled inner lip with only 8 mm above
    // the tyre. Shape both skins once, before LOD generation and cutting
    // the bumpers. Keep the clearance fixed through suspension movement.
    for v in body.vertices.iter_mut().chain(&mut glass.vertices) {
        let [x, y, z] = v.p;
        if v.props[3] != 0. || x.abs() < 0.67 || y < 0.20 {
            continue;
        }
        let hub = def.hub(if z > 0. { 2 } else { 0 });
        let radial = Vec3::new(0., y - hub.y, z - hub.z);
        let r = radial.length();
        if !(0.33..0.54).contains(&r) {
            continue;
        }
        let dir = radial / r;
        let side = ((x.abs() - 0.67) / 0.065).clamp(0., 1.);
        let top = dir.y.clamp(0., 1.);
        let rise = (0.018 + top * (engine_core::BUMP_STOP - 0.012)) * (0.54 - r) / 0.175
            * side
            * ((y - 0.20) / 0.12).clamp(0., 1.);
        v.p = (Vec3::from(v.p) + dir * rise).into();
    }
    Ok((body, glass))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_model() {
        let root = Path::new("../../assets");
        let d = Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let a = Assets::load(root, &d).unwrap();
        assert_eq!(a.body.vertices.len() + a.glass.vertices.len(), 169982 + 53);
        for i in 0..4 {
            let mut min = Vec3::splat(1e6);
            let mut max = -min;
            for v in a
                .body
                .vertices
                .iter()
                .filter(|v| v.props[3] == (i + 1) as f32)
            {
                min = min.min(v.p.into());
                max = max.max(v.p.into());
            }
            assert!(((max + min) * 0.5).distance(d.hub(i)) < 0.003);
            assert!(min.y.abs() < 0.001);
        }
        assert!(a.body.vertices.iter().filter(|v| v.props[3] == 9.).count() > 1800);
        let n = |id| a.body.vertices.iter().filter(|v| v.props[3] == id).count();
        assert_eq!((n(15.), n(16.)), (389, 831));
        for tri in a.body.indices.as_chunks::<3>().0 {
            let id = a.body.vertices[tri[0] as usize].props[3];
            if id >= 15. {
                assert!(
                    tri.iter()
                        .all(|&i| a.body.vertices[i as usize].props[3] == id)
                );
            }
        }
        let mut panes = [0usize; 6];
        for v in &a.glass.vertices {
            panes[v.uv[1] as usize] += 1;
        }
        assert_eq!(panes[1..], [389, 261, 490, 378, 126]);
        for tri in a.glass.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| a.glass.vertices[i as usize].uv[1]);
            assert!(a == b && b == c);
        }
        assert!(a.tree.width() >= 1024);
    }
}
