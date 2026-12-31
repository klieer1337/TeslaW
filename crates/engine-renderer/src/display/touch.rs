//! Inverse mapping from the projected GLB display surface to logical panel pixels.
use super::{ConsolePage, Refresh, panel::WIPER_SLOTS, traffic::FLOOR};
use engine_core::{Car, WiperMode};
use glam::{Mat3, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConsoleAction {
    Trip,
    Lights,
    Defrost,
    Wipers,
    Wiper(WiperMode),
    Assist,
    Map,
    Dome,
    Expand,
}

// The physical mesh is planar. Three vertices with independent UVs define
// the whole surface, even on an ultrawide viewport or with suspension tilt.
pub(super) struct Surface {
    points: [Vec3; 3],
    uv: Mat3,
}
impl Surface {
    pub fn from_mesh(mesh: &engine_scene::Mesh) -> Option<Self> {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|ids| {
                let tri = ids.map(|i| &mesh.vertices[i as usize]);
                if tri[0].props[2] != 7. {
                    return None;
                }
                let [a, b, c] = tri.map(|v| Vec2::from(v.uv).extend(1.));
                let uv = Mat3::from_cols(a, b, c);
                (uv.determinant().abs() > 1e-6).then(|| Self {
                    points: tri.map(|v| v.p.into()),
                    uv,
                })
            })
            .max_by(|a, b| {
                a.uv.determinant()
                    .abs()
                    .total_cmp(&b.uv.determinant().abs())
            })
    }
    fn projected(&self, car: &Car, aspect: f32) -> Mat3 {
        let mut camera = crate::View::console(car, aspect);
        camera.eye -= car.pos;
        camera.aim -= car.pos;
        let vp = camera.matrix(aspect);
        let [a, b, c] = self.points.map(|p| {
            let q = vp * (car.body() * p).extend(1.);
            Vec3::new(q.x, q.y, q.w)
        });
        Mat3::from_cols(a, b, c)
    }
    pub fn pick(&self, car: &Car, aspect: f32, at: Vec2) -> Option<Vec2> {
        let screen = Vec3::new(at.x * 2. - 1., 1. - at.y * 2., 1.);
        let uv = self.uv * self.projected(car, aspect).inverse() * screen;
        let p = uv.truncate() / uv.z;
        (p.cmpge(Vec2::ZERO).all() && p.cmple(Vec2::ONE).all())
            .then_some(p * Vec2::new(1440., 720.))
    }
}
pub(super) fn action(last: Refresh, at: Vec2) -> Option<ConsoleAction> {
    use ConsoleAction::*;
    let Vec2 { x, y } = at;
    if y >= FLOOR {
        return match x {
            0.0..=325. | 1110.0..=1440. if !last.backup => Some(Trip),
            350.0..=466. => Some(Lights),
            470.0..=582. => Some(Defrost),
            589.0..=701. => Some(Wipers),
            708.0..=816. => Some(Assist),
            825.0..=935. if !last.backup => Some(Map),
            944.0..=1050. => Some(Dome),
            _ => None,
        };
    }
    if last.backup {
        return None;
    }
    if last.wipers.is_some() && (511. ..602.).contains(&y) && (719. ..1404.).contains(&x) {
        return WIPER_SLOTS
            .iter()
            .find(|(_, center, w)| (x - center).abs() <= w * 0.5)
            .map(|(mode, _, _)| Wiper(*mode));
    }
    if last.console.page == ConsolePage::Expanded || x < super::SPLIT {
        return Some(Expand);
    }
    if last.console.page == ConsolePage::Trip {
        return Some(Map);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn touch_coordinates_follow_the_mesh_and_camera() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let def = engine_core::Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let (body, _) = engine_scene::load_car(&root.join(&def.file), &def).unwrap();
        let screen = Surface::from_mesh(&body).unwrap();
        let mut car = Car::spawn(8192.);
        car.roll = 0.07;
        car.pitch = -0.04;
        for aspect in [4. / 3., 16. / 9., 21. / 9.] {
            for target in [
                Vec2::new(880., 672.),
                Vec2::new(406., 672.),
                Vec2::new(391., 303.),
            ] {
                let v = screen.projected(&car, aspect)
                    * screen.uv.inverse()
                    * (target / Vec2::new(1440., 720.)).extend(1.);
                let point = Vec2::new(1. + v.x / v.z, 1. - v.y / v.z) * 0.5;
                assert!(screen.pick(&car, aspect, point).unwrap().distance(target) < 0.02);
            }
            assert!(screen.pick(&car, aspect, Vec2::ZERO).is_none());
        }
    }
}
