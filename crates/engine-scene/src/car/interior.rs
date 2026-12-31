use super::Vertex;

pub(super) fn finish(name: &str, vertices: &mut [Vertex], indices: &[u32]) {
    if matches!(name, "GlossyInterior" | "carBrand") {
        retain_complete_parts(vertices, indices);
    }
    if name == "GlossyInterior" {
        for v in vertices {
            // Leather on the wheel, satin trim elsewhere.
            v.props[0] = if v.props[3] == 9. { 0.68 } else { 0.54 };
        }
    }
}

/// The pedal faces are a separate material from their grooves and arms.
/// Select complete indexed components, never a portion of the footwell.
pub(super) fn pedals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut found = false;
    for v in vertices.iter_mut() {
        let [x, y, z] = v.p;
        if v.props[3] != 0. || !(0.32..0.427).contains(&y) || !(-1.114..-0.98).contains(&z) {
            continue;
        }
        if (-0.307..-0.263).contains(&x) {
            v.props[3] = 15.;
        } else if (-0.417..-0.326).contains(&x) {
            v.props[3] = 16.;
        } else {
            continue;
        }
        found = true;
    }
    if found {
        retain_complete_parts(vertices, indices);
        for v in vertices {
            if v.props[3] >= 15. {
                // The stock mesh buries the lower edge in the sloped
                // carpet even at rest. Clear the mat and seat the end
                // of each lever behind the bulkhead through its arc.
                v.p[1] += 0.011;
                if v.p[2] < -1.085 {
                    v.p[2] -= 0.021;
                }
                v.uv = [-2., 0.];
                v.props[0] = if v.rgb[0] > 0.1 { 0.39 } else { 0.78 };
            }
        }
    }
}

fn components(count: usize, indices: &[u32]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<_> = (0..count).collect();
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let r = root(&mut parent, a as usize);
        for i in [b, c] {
            let other = root(&mut parent, i as usize);
            parent[other] = r;
        }
    }
    (0..count).map(|i| root(&mut parent, i)).collect()
}

/// Glass primitives also contain the lamp covers. Tag connected panes
/// once, in the unmodified model, so even the curved corners share one
/// material and one damage mask. UV.y is unused on the original glass.
pub(super) fn panes(vertices: &mut [Vertex], indices: &[u32]) {
    let groups = components(vertices.len(), indices);
    let mut bounds = vec![
        (
            glam::Vec3::splat(f32::INFINITY),
            glam::Vec3::splat(f32::NEG_INFINITY)
        );
        vertices.len()
    ];
    for (v, &group) in vertices.iter().zip(&groups) {
        let (lo, hi) = &mut bounds[group];
        *lo = lo.min(v.p.into());
        *hi = hi.max(v.p.into());
    }
    for (v, group) in vertices.iter_mut().zip(groups) {
        let (lo, hi) = bounds[group];
        v.uv[1] = if hi.y < 1.01 {
            0.
        } else if lo.x < 0. && hi.x > 0. {
            if hi.z < 0. {
                1.
            } else if lo.z < 0. {
                2.
            } else {
                3.
            }
        } else if lo.z < 0. {
            4.
        } else {
            5.
        };
    }
}

/// Keep a steering candidate only if its entire indexed component is inside the
/// wheel bounds. Do not weld seams: the column and the rotating hub touch.
fn retain_complete_parts(vertices: &mut [Vertex], indices: &[u32]) {
    let groups = components(vertices.len(), indices);
    for i in 0..vertices.len() {
        if vertices[i].props[3] == 0. {
            vertices[groups[i]].props[3] = 0.;
        }
    }
    for i in 0..vertices.len() {
        vertices[i].props[3] = vertices[groups[i]].props[3];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn reject_entire_column_across_multiple_faces() {
        let mut v = [Vertex::zeroed(); 8];
        for vertex in &mut v {
            vertex.props[3] = 9.;
        }
        v[4].props[3] = 0.;
        retain_complete_parts(&mut v, &[0, 1, 2, 1, 2, 3, 2, 3, 4, 5, 6, 7]);
        assert_eq!(v.map(|p| p.props[3]), [0., 0., 0., 0., 0., 9., 9., 9.]);
    }

    #[test]
    fn model3_rigid_parts_and_display() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let def = engine_core::Definition::read(&assets.join("vehicles/model3.json")).unwrap();
        let (body, glass) = crate::load_car(&assets.join(&def.file), &def).unwrap();
        for mesh in [&body, &glass] {
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| mesh.vertices[i as usize].props[3]);
                assert!(a == b && b == c, "split bone at {tri:?}");
            }
        }
        let count = |f: fn(&Vertex) -> bool| body.vertices.iter().filter(|v| f(v)).count();
        assert_eq!(count(|v| v.props[3] == 9.), 2677);
        assert_eq!(count(|v| v.props[2] == 6.), 1418);
        assert_eq!(count(|v| v.props[2] == 7.), 150);
    }
}
