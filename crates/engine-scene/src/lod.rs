use super::Mesh;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Preserve hard material boundaries while collapsing very small features.
pub fn cluster(mesh: &Mesh) -> Mesh {
    let mut result = Mesh::default();
    let mut map = HashMap::new();
    let mut normals = Vec::new();
    let remap: Vec<u32> = mesh
        .vertices
        .iter()
        .map(|v| {
            // Thin light strips otherwise disappear at the traffic LOD switch.
            let density = match v.props[2] {
                4. | 5. => 52.,
                // Do not collapse opposing faces of the tiny mirror housings
                // or let the display fold into its dashboard at a distance.
                6. | 7. => 128.,
                _ if v.p[0].abs() > 0.83 && v.p[1] > 0.85 && (-0.75..-0.42).contains(&v.p[2]) => {
                    64.
                }
                1. => 23.,
                _ => 16.,
            };
            let cell = (Vec3::from(v.p) * density).round().as_ivec3();
            let key = (cell, v.rgb.map(f32::to_bits), v.props.map(f32::to_bits));
            let index = *map.entry(key).or_insert_with(|| {
                let i = result.vertices.len() as u32;
                result.vertices.push(*v);
                normals.push(Vec3::ZERO);
                i
            });
            let normal = Vec3::from(v.n);
            let sum = &mut normals[index as usize];
            // Prevent the back of a thin panel from cancelling its front normal.
            *sum += if sum.dot(normal) < 0. {
                -normal
            } else {
                normal
            };
            index
        })
        .collect();
    for (v, n) in result.vertices.iter_mut().zip(normals) {
        v.n = n.normalize_or(Vec3::from(v.n)).into();
    }
    // Both passes are two-sided. A collapsed face may be emitted several times
    // with different winding. Keep one copy aligned with the shading normals.
    let mut seen = HashSet::with_capacity(result.vertices.len() * 2);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let mut ids = tri.map(|i| remap[i as usize]);
        let [a, b, c] = ids;
        if a == b || b == c || a == c {
            continue;
        }
        let mut key = ids;
        key.sort_unstable();
        if !seen.insert(key) {
            continue;
        }
        let [p, q, r] = ids.map(|i| Vec3::from(result.vertices[i as usize].p));
        let face = (q - p).cross(r - p);
        if face.length_squared() < 1e-22 {
            continue;
        }
        let [na, nb, nc] = ids.map(|i| Vec3::from(result.vertices[i as usize].n));
        if face.dot(na + nb + nc) < 0. {
            ids.swap(1, 2);
        }
        result.indices.extend(ids);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincident_faces_keep_distinct_materials() {
        let mut mesh = Mesh::default();
        let quad = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y];
        for roughness in [0.2, 0.7] {
            let base = mesh.vertices.len();
            mesh.quad(quad, [1.; 3], 0., [[0.; 2]; 4]);
            for v in &mut mesh.vertices[base..] {
                v.props[0] = roughness;
            }
        }
        mesh.indices.extend([2, 1, 0, 0, 1, 1]);
        let lod = cluster(&mesh);
        assert_eq!(lod.vertices.len(), 8);
        assert_eq!(lod.indices.len(), 12);
    }
}
