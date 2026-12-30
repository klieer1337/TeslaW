//! Inspect source material/UV data and check the actual runtime meshes.
//! cargo run --release -p engine-scene --example asset_audit
use anyhow::{Context, Result, ensure};
use engine_core::Definition;
use engine_scene::{Assets, Chunk, Mesh, Tree, Vertex};
use glam::{Vec2, Vec3};
use image::RgbaImage;
use std::{path::Path, time::Instant};

fn inspect_source(file: &Path) -> Result<()> {
    let doc = gltf::Gltf::open(file)?;
    let blob = doc.blob.as_deref().context("missing GLB payload")?;
    println!(
        "{} materials, {} images",
        doc.materials().len(),
        doc.images().len()
    );
    println!(
        "{:<22} {:>8} {:>9} {:>10} {:>7} {:>7}",
        "material", "verts", "triangles", "bad UV0", "rough", "metal"
    );
    let (mut total, mut bad_uv) = (0, 0);
    for prim in doc.meshes().flat_map(|mesh| mesh.primitives()) {
        let mat = prim.material();
        let name = mat.name().unwrap_or("<unnamed>");
        let pbr = mat.pbr_metallic_roughness();
        ensure!(
            prim.mode() == gltf::mesh::Mode::Triangles,
            "{name}: expected triangles"
        );
        let reader = prim.reader(|b| (b.index() == 0).then_some(blob));
        let n = reader.read_positions().context("missing positions")?.len();
        let uv = reader
            .read_tex_coords(0)
            .map(|uv| uv.into_f32().map(Vec2::from).collect::<Vec<_>>());
        if let Some(uv) = &uv {
            ensure!(
                uv.len() == n && uv.iter().all(|v| v.is_finite()),
                "{name}: invalid UV0"
            );
        }
        let indices: Vec<_> = reader
            .read_indices()
            .context("non-indexed geometry")?
            .into_u32()
            .collect();
        ensure!(
            indices.len().is_multiple_of(3) && indices.iter().all(|&i| (i as usize) < n),
            "{name}: invalid indices"
        );
        let count = indices.len() / 3;
        let bad = indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|tri| {
                let Some(uv) = &uv else { return true };
                let [a, b, c] = [0, 1, 2].map(|i| uv[tri[i] as usize]);
                (b - a).perp_dot(c - a).abs() < 1e-10
            })
            .count();
        println!(
            "{name:<22} {n:>8} {count:>9} {bad:>10} {:>7.3} {:>7.3}",
            pbr.roughness_factor(),
            pbr.metallic_factor()
        );
        total += count;
        bad_uv += bad;
    }
    println!("Source triangles with missing or collapsed UV0: {bad_uv}/{total}");
    Ok(())
}

fn bytes(mesh: &Mesh) -> usize {
    mesh.vertices.len() * size_of::<Vertex>() + mesh.indices.len() * size_of::<u32>()
}

fn inspect_mesh(name: &str, mesh: &Mesh) -> Result<usize> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for v in &mesh.vertices {
        let p = Vec3::from(v.p);
        ensure!(
            p.is_finite() && Vec3::from(v.n).is_normalized(),
            "{name}: invalid position or normal"
        );
        ensure!(
            v.rgb
                .iter()
                .chain(&v.props)
                .chain(&v.uv)
                .all(|x| x.is_finite()),
            "{name}: invalid material or UV"
        );
        lo = lo.min(p);
        hi = hi.max(p);
    }
    ensure!(
        !mesh.indices.is_empty() && mesh.indices.len().is_multiple_of(3),
        "{name}: invalid triangles"
    );
    let (mut split, mut collapsed, mut reversed) = (0, 0, 0);
    let mut faces = std::collections::HashSet::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        ensure!(
            tri.iter().all(|&i| (i as usize) < mesh.vertices.len()),
            "{name}: index out of bounds"
        );
        let [a, b, c] = [0, 1, 2].map(|i| &mesh.vertices[tri[i] as usize]);
        let mut key = [tri[0], tri[1], tri[2]];
        key.sort_unstable();
        faces.insert(key);
        split += usize::from(a.props[3] != b.props[3] || a.props[3] != c.props[3]);
        let face = (Vec3::from(b.p) - Vec3::from(a.p)).cross(Vec3::from(c.p) - Vec3::from(a.p));
        if face.length_squared() < 1e-22 {
            collapsed += 1;
        } else if face.dot(Vec3::from(a.n) + Vec3::from(b.n) + Vec3::from(c.n)) < 0. {
            reversed += 1;
        }
    }
    println!(
        "{name}: {} verts, {} triangles, {} bytes, min {lo:.4} max {hi:.4} m, split bones {split}, tiny {collapsed}, opposed normals {reversed}, duplicate faces {}",
        mesh.vertices.len(),
        mesh.indices.len() / 3,
        bytes(mesh),
        mesh.indices.len() / 3 - faces.len()
    );
    Ok(split)
}

fn texture_bytes(image: &RgbaImage, levels: u32) -> u64 {
    let (w, h) = image.dimensions();
    (0..levels)
        .map(|i| 4 * u64::from((w >> i).max(1)) * u64::from((h >> i).max(1)))
        .sum()
}

fn audit_textures(assets: &Assets) -> Result<()> {
    let mut total = 0;
    for (name, image, cutoff) in [("spruce", &assets.tree, 108), ("bough", &assets.bough, 102)] {
        let (w, h) = image.dimensions();
        let pixels = image.as_raw().len() / 4;
        let kept = image.pixels().filter(|p| p[3] >= cutoff).count();
        ensure!(
            kept > 0 && kept < pixels,
            "{name}: missing cutout or opaque region"
        );
        let bytes = texture_bytes(image, 8);
        total += bytes;
        println!(
            "{name}: {w}x{h}, 8 sRGB levels, {bytes} bytes, base coverage {:.2}%",
            100. * kept as f64 / pixels as f64
        );
    }
    let layers = ["aggregate", "powder", "bark", "leather"];
    ensure!(
        assets.surfaces.len() == layers.len(),
        "unexpected material layer count"
    );
    for (idx, (name, image)) in layers.iter().zip(&assets.surfaces).enumerate() {
        ensure!(image.dimensions() == (512, 512), "{name}: unexpected size");
        ensure!(
            !assets.surfaces[..idx].contains(image),
            "{name}: duplicate layer"
        );
        let mut min = [255; 4];
        let mut max = [0; 4];
        let mut sums = [0u64; 4];
        for pixel in image.pixels() {
            for ch in 0..4 {
                min[ch] = min[ch].min(pixel[ch]);
                max[ch] = max[ch].max(pixel[ch]);
                sums[ch] += u64::from(pixel[ch]);
            }
        }
        ensure!(
            (0..4).all(|ch| min[ch] < max[ch]),
            "{name}: constant channel, RGBA range {min:?}..{max:?}"
        );
        let means = sums.map(|s| s as f64 / (512. * 512.));
        let bytes = texture_bytes(image, 10);
        total += bytes;
        println!(
            "{name}: 512x512, 10 UNORM levels, {bytes} bytes, slopes/relief/roughness {min:?}..{max:?}, mean {means:.2?}"
        );
    }
    println!("Forest and surface textures including mips: {total} bytes (payload only)");
    Ok(())
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let def = Definition::read(&root.join("vehicles/model3.json"))?;
    inspect_source(&root.join(&def.file))?;
    let start = Instant::now();
    let assets = Assets::load(&root, &def)?;
    println!("Assets::load (warm file cache): {:.2?}", start.elapsed());
    let split = inspect_mesh("body", &assets.body)?
        + inspect_mesh("glass", &assets.glass)?
        + inspect_mesh("far", &assets.far)?;
    let spruce = engine_scene::spruce_mesh();
    inspect_mesh("spruce (unit height)", &spruce)?;
    for tri in spruce.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| Vec2::from(spruce.vertices[i as usize].uv));
        ensure!((b - a).perp_dot(c - a).abs() > 1e-10, "collapsed tree UV");
    }
    audit_textures(&assets)?;
    let mut batches = [std::time::Duration::ZERO; 21];
    let mut size = 0;
    for t in &mut batches {
        let start = Instant::now();
        size = (-5..=5)
            .map(|id| {
                let c = std::hint::black_box(Chunk::generate(id));
                bytes(&c.land) + c.trees.len() * size_of::<Tree>()
            })
            .sum::<usize>();
        *t = start.elapsed();
    }
    batches.sort_unstable();
    println!(
        "11 chunks: {size} bytes, CPU generation + drop (21 batches) p50 {:.2?}, p95 {:.2?}",
        batches[10], batches[19]
    );
    ensure!(split == 0, "{split} triangles straddle rigid bones");
    Ok(())
}
