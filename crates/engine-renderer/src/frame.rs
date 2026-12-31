use bytemuck::{Pod, Zeroable};
use engine_core::{Car, Definition, Driver, Weather, road};
use glam::{Mat4, Quat, Vec3};

fn shadow_matrix(pos: Vec3, sun: Vec3, range: f32, quality: u8) -> Mat4 {
    // Keep the sun basis independent of vehicle translation. Snap only the
    // two projected axes so sub-texel motion cannot move the shadow lattice.
    let rotation = Mat4::look_to_rh(Vec3::ZERO, -sun, Vec3::Y);
    let center = rotation.transform_point3(pos);
    let texel = (2. * range) / super::gpu::Shadows::resolution(quality) as f32;
    let xy = (center.truncate() / texel).round() * texel;
    let view = Mat4::from_translation(-xy.extend(center.z + 137.)) * rotation;
    Mat4::orthographic_rh(-range, range, -range, range, 0.2, 310.) * view
}

#[derive(Clone, Copy)]
pub struct View {
    pub eye: Vec3,
    pub aim: Vec3,
    pub fov: f32,
}
impl View {
    /// The physical centre screen stays in the car. Fit its whole bezel even at 4:3.
    pub fn console(car: &Car, aspect: f32) -> Self {
        Self {
            eye: car.pos + car.body() * Vec3::new(-0.02, 1.04, -0.09),
            aim: car.pos + car.body() * Vec3::new(0., 0.848, -0.62),
            fov: (2. * (0.22f32.max(0.39 / aspect)).atan()).to_degrees(),
        }
    }
    /// Dedicated camera under the steering column, rigid to the chassis.
    pub fn footwell(car: &Car) -> Self {
        Self {
            eye: car.pos + car.body() * Vec3::new(-0.355, 0.538, -0.41),
            aim: car.pos + car.body() * Vec3::new(-0.352, 0.373, -1.01),
            fov: 27.,
        }
    }
    // At infinity only the lens and orientation matter. Inverting the full
    // world projection loses precision as the car gets kilometres from zero.
    fn sky_rays(&self, aspect: f32) -> Mat4 {
        let forward = (self.aim - self.eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let h = (0.5 * self.fov.to_radians()).tan();
        Mat4::from_cols(
            (right * (aspect * h)).extend(0.),
            (up * h).extend(0.),
            forward.extend(0.),
            glam::Vec4::W,
        )
    }

    pub fn matrix(&self, aspect: f32) -> Mat4 {
        self.relative_matrix(aspect, Vec3::ZERO)
    }

    fn relative_matrix(&self, aspect: f32, origin: Vec3) -> Mat4 {
        // Reverse the depth interval for D32Float. The near plane maps to
        // one and the far plane to zero, including the rear camera.
        Mat4::perspective_rh(self.fov.to_radians(), aspect, 335., 0.045)
            * Mat4::look_to_rh(
                self.eye - origin,
                (self.aim - self.eye).normalize(),
                Vec3::Y,
            )
    }
}
/// Continuous optical state and the two independent lamp circuits.
#[derive(Clone, Copy, Debug, Default)]
pub struct Optics {
    pub high: f32,
    pub blink: [bool; 2],
    pub mist: f32,
    pub heat: f32,
    pub dome: f32,
    pub lever: f32,
    pub stalk: f32,
}

pub struct Frame<'a> {
    pub camera: View,
    pub car: &'a Car,
    pub drivers: &'a [Driver],
    pub vehicle: &'a Definition,
    pub time: f32,
    pub wipers: engine_core::Wipers,
    pub weather: Weather,
    pub color: [f32; 3],
    pub lights: bool,
    pub optics: Optics,
    pub customization: engine_core::Customization,
    pub shadows: u8,
    pub reflections: bool,
    pub textures: bool,
    pub aa: u8,
    pub bloom: bool,
    pub effects: u8,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Globals {
    pub(super) vp: [f32; 16],
    sky_rays: [f32; 16],
    pub(super) near: [f32; 16],
    pub(super) far: [f32; 16],
    eye: [f32; 4],
    sun: [f32; 4],
    air: [f32; 4],
    climate: [f32; 4],
    paint: [f32; 4],
    car: [f32; 4],
    ahead: [f32; 4],
    prefs: [f32; 4],
    models: [[f32; 16]; 22],
    motion: [f32; 4],
    wheels: [[f32; 4]; 4],
    traffic: [[f32; 4]; 5],
    pub(crate) instruments: [f32; 4],
    ends: [[f32; 4]; 6],
    sides: [[f32; 4]; 6],
    impact: [f32; 4],
    impulse: [f32; 4],
    drift: [f32; 4],
    scrape: [f32; 4],
    light: Light,
    pub(super) lamps: [[f32; 16]; 2],
    pub(super) lamp_state: [f32; 4],
    pub(super) relative_vp: [f32; 16],
    pub(super) chimneys: [[f32; 4]; 12],
    pub(super) probe_origins: [[f32; 4]; 6],
    water: [f32; 4],
    wipe: [f32; 4],
    exposure: [f32; 4],
    arcs: [[f32; 4]; 2],
    cut: [f32; 4],
    curve: [[f32; 4]; 12],
    rest: [[f32; 4]; 25],
    optics: [f32; 4],
    signals: [[f32; 4]; 6],
    cabin_sources: [[f32; 4]; 4],
    equipment: [f32; 4],
    winter: [f32; 4],
    accumulation: [f32; 4],
    flanks: [f32; 4],
    road_spray: [f32; 4],
    reverse_spray: [f32; 4],
    fittings: [f32; 4],
    panels: [[f32; 4]; 2],
    rims: [[f32; 4]; 4],
    hubs: [[f32; 4]; 4],
    glass_origin: [[f32; 4]; 6],
    glass_repeat: [[f32; 4]; 6],
}

// Use car-relative coordinates for both shadow rasterization and lookup.
// The two lenses remain separated even kilometres away from the origin.
fn lamp_projection(body: Quat, side: f32) -> Mat4 {
    let lens = Vec3::new(side * 0.655, 0.69, -2.23);
    Mat4::perspective_rh(0.47, 3.2, 0.18, 176.)
        * Mat4::from_rotation_x(0.052)
        * Mat4::from_translation(-lens)
        * Mat4::from_quat(body.conjugate())
}

fn lamp_state(f: &Frame<'_>) -> [f32; 4] {
    let mut output = [0.; 4];
    if f.lights {
        for (i, power) in output[..2].iter_mut().enumerate() {
            let damage = ((f.car.dents.ends[i] - 0.27) / 0.34).clamp(0., 1.);
            *power = 1. - damage * damage * (3. - 2. * damage);
        }
    }
    // At midday only a weak fill remains. Fade depth comparisons before
    // skipping the atlas, including during dynamic weather transitions.
    output[2] = if f.shadows != 0 {
        ((0.99 - f.weather.day()) * 5.).clamp(0., 1.)
    } else {
        0.
    };
    output[3] = (f.car.steering_input() * 0.36).clamp(-0.115, 0.115);
    output
}

// RGB is linear radiance. W stores sun visibility, dusk, sky clarity
// and headlamp intensity respectively. See Globals in scene.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Light {
    direct: [f32; 4],
    ambient: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
}

fn lighting(w: Weather) -> (Vec3, Light) {
    let (elevation, east) = ((w.hour - 6.) * std::f32::consts::PI / 12.).sin_cos();
    // Let the sun sink through the horizon before the night light rises.
    // A mirrored absolute elevation would turn sunset into a second sunrise.
    let sun = Vec3::new(
        0.75 * elevation - 0.058 * east,
        (0.065 + 0.8 * elevation)
            .max(0.008)
            .max(-0.74 * elevation - 0.085),
        east,
    )
    .normalize();
    let smooth = |x: f32| {
        let t = x.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let day = w.day();
    let clear = 1. - w.clouds;
    let beam = day * (1. - smooth((w.clouds - 0.36) / 0.58)) * (1. - w.clouds * 0.52);
    let dusk = (1. - smooth((elevation - 0.045) / 0.41)) * clear * smooth(day * 3.5);
    let direct = Vec3::new(1.02, 0.94, 0.82).lerp(Vec3::new(1.6, 0.58, 0.19), dusk) * (4.4 * beam)
        + Vec3::new(0.08, 0.14, 0.28) * ((1. - day) * clear);
    let ambient = Vec3::new(0.034, 0.049, 0.069).lerp(
        Vec3::new(0.29, 0.41, 0.62)
            .lerp(Vec3::new(0.54, 0.61, 0.70), w.clouds)
            .lerp(Vec3::new(0.30, 0.31, 0.49), dusk),
        day,
    );
    let horizon = Vec3::new(0.020, 0.039, 0.068).lerp(
        Vec3::new(0.39, 0.59, 0.81)
            .lerp(Vec3::new(0.68, 0.78, 0.89), w.clouds)
            .lerp(Vec3::new(1.74, 0.51, 0.15), dusk),
        day,
    ) + Vec3::new(0.53, 0.12, 0.027)
        * (clear * smooth((elevation + 0.21) / 0.16) * (1. - smooth(day * 2.)));
    let zenith = Vec3::new(0.002, 0.005, 0.016).lerp(
        Vec3::new(0.025, 0.143, 0.39)
            .lerp(Vec3::new(0.25, 0.33, 0.46), w.clouds)
            .lerp(Vec3::new(0.056, 0.084, 0.23), dusk),
        day,
    );
    (
        sun,
        Light {
            direct: direct.extend(beam).into(),
            ambient: ambient.extend(dusk).into(),
            horizon: horizon.extend(clear).into(),
            zenith: zenith.extend(0.16 + 2.83 * (1. - day)).into(),
        },
    )
}
// Reduce the moving lights to two roadside lamps and the two strongest
// pairs of headlights. Coordinates stay in the cabin's local frame.
fn cabin_sources(f: &Frame) -> [[f32; 4]; 4] {
    let mut lights = [[0.; 4]; 4];
    if f.weather.day() >= 1. {
        return lights;
    }
    let to_local = f.car.body().conjugate();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        if let Some(bulb) = engine_scene::roadside_bulb(-f.car.pos.z, side) {
            let delta = bulb - f.car.pos;
            let power = (1. - (delta.z / 24.).powi(2)).max(0.).powi(2);
            lights[i] = (to_local * delta).extend(power).into();
        }
    }
    for driver in f.drivers {
        let beam = Quat::from_rotation_y(-driver.yaw()) * Vec3::NEG_Z;
        let delta = driver.pos() + beam * 2.23 + Vec3::Y * 0.69 - f.car.pos;
        let z = -beam.dot(delta);
        if !(-2.0..46.).contains(&z) {
            continue;
        }
        let side = beam.cross(Vec3::Y).dot(delta);
        let width = 3.1 + z * 0.23;
        let intact = driver.dents.ends[..2]
            .iter()
            .map(|v| 1. - ((v - 0.27) / 0.34).clamp(0., 1.))
            .sum::<f32>()
            * 0.5;
        let power = intact * ((z + 2.) / 4.).min(1.) * (1. - (z / 46.).powi(2)).powi(2)
            / (1. + (side / width).powi(2) + 0.002 * z * z);
        if power > lights[3][3] {
            lights[3] = (to_local * delta).extend(power).into();
            if power > lights[2][3] {
                lights.swap(2, 3);
            }
        }
    }
    lights
}

impl Globals {
    // Reject only if every corner of the insert is outside one plane.
    // Re-evaluate on every frame, including a one-frame glance or camera cut.
    pub(super) fn visible_glass(&self, [min, max]: [Vec3; 2]) -> bool {
        let clip = (Mat4::from_cols_array(&self.relative_vp)
            * Mat4::from_cols_array(&self.models[0]))
        .transpose();
        let center = ((max + min) * 0.5).extend(1.);
        let half = ((max - min) * 0.5 + Vec3::splat(0.012)).extend(0.);
        let w = clip.w_axis;
        [
            w + clip.x_axis,
            w - clip.x_axis,
            w + clip.y_axis,
            w - clip.y_axis,
        ]
        .iter()
        .all(|p| p.dot(center) + p.abs().dot(half) >= 0.)
    }

    pub(super) fn mirror(&self, camera: View, aspect: f32, car: Vec3) -> Self {
        let mut rear = *self;
        rear.vp = camera.matrix(aspect).to_cols_array();
        rear.relative_vp = camera.relative_matrix(aspect, car).to_cols_array();
        rear.sky_rays = camera.sky_rays(aspect).to_cols_array();
        rear.eye = camera.eye.extend(self.eye[3]).into();
        rear.instruments[1..].fill(0.);
        rear.prefs[2] = 1.7;
        rear.probe_origins = [[0.; 4]; 6];
        rear
    }
    pub(super) fn reflected(&self, projection: Mat4, sky: Mat4, eye: Vec3, car: Vec3) -> Self {
        let mut face = *self;
        face.vp = (projection * Mat4::from_translation(-eye)).to_cols_array();
        face.relative_vp = (projection * Mat4::from_translation(car - eye)).to_cols_array();
        face.sky_rays = sky.to_cols_array();
        face.eye = eye.extend(self.eye[3]).into();
        face.instruments[1..].fill(0.);
        face.prefs[3] = 0.;
        // The probe pass has no sampled access to its own target.
        face.probe_origins = [[0.; 4]; 6];
        face
    }
    pub(crate) fn casts_shadows(&self) -> bool {
        self.prefs[0] > 0.
    }
    pub(crate) fn casts_lamps(&self) -> bool {
        self.lamp_state[2] > 0. && self.lamp_state[..2].iter().any(|&p| p > 0.)
    }
}
impl Frame<'_> {
    pub(crate) fn globals(&self, aspect: f32, imperial: bool) -> Globals {
        let car = self.car;
        let vp = self.camera.matrix(aspect);
        let mut models = [[0.; 16]; 22];
        // Keep the entire articulation local, including suspension and
        // steering pivots. Even a single addition of car.pos loses millimetres.
        let body = Mat4::from_quat(car.body());
        models[0] = body.to_cols_array();
        let translate = Mat4::from_translation;
        let mut hubs = [[0.; 4]; 4];
        for (i, w) in car.wheels.iter().enumerate() {
            let hub = self.vehicle.hub(i);
            // A bent upright tucks the top of the wheel into the well.
            // Keep the rotor, rim and tyre on the same kingpin.
            let damage = car.corner_damage(i);
            let side = hub.x.signum();
            let compression = w.compression;
            let camber =
                side * (0.043 * damage + 0.085 * w.damage.bend + 0.38 * compression.max(0.));
            let center = car.bent_hub(self.vehicle, i) + Vec3::Y * compression;
            let floor =
                (car.body() * center).y - w.loaded_radius(self.vehicle.radius) + w.bump.min(0.015);
            hubs[i] = center.extend(floor).to_array();
            let pivot = body
                * translate(center)
                * Mat4::from_rotation_y(-w.steer)
                * Mat4::from_rotation_z(camber);
            models[i + 1] =
                (pivot * Mat4::from_rotation_x(-w.angle) * translate(-hub)).to_cols_array();
            models[i + 5] = (pivot * translate(-hub)).to_cols_array();
        }
        let center = (Vec3::from(self.vehicle.steering_center) - Vec3::from(self.vehicle.origin))
            * Vec3::new(-1., 1., -1.)
            * self.vehicle.meters_per_unit;
        models[9] = (body
            * translate(center)
            * Mat4::from_axis_angle(
                // The Model 3 rim plane is tilted 15 degrees towards the driver.
                Quat::from_rotation_x(-15_f32.to_radians()) * Vec3::Z,
                -car.steering_input() * 12.7,
            )
            * translate(-center))
        .to_cols_array();
        let pedals = car.cabin.pedals();
        let hinge = |pivot: Vec3, q: Quat| {
            (body * translate(pivot) * Mat4::from_quat(q) * translate(-pivot)).to_cols_array()
        };
        // The GLB stops at the firewall. The actual hinges are up
        // under the dash so the pads travel forward, clear of the mat.
        models[15] = hinge(
            Vec3::new(-0.284, 0.565, -0.922),
            Quat::from_rotation_x(0.136 * pedals.x),
        );
        models[16] = hinge(
            Vec3::new(-0.371, 0.565, -0.945),
            Quat::from_rotation_x(0.166 * pedals.y),
        );
        models[17] = hinge(engine_core::HANGER, car.cabin.rotation());
        models[18] = hinge(
            engine_scene::STALK,
            Quat::from_rotation_z(self.optics.lever * 0.19),
        );
        models[19] = hinge(
            engine_scene::STALK,
            Quat::from_rotation_z(-self.optics.stalk * 0.15),
        );
        for (i, panel) in car.loose.iter().enumerate() {
            models[20 + i] = if let Some(part) = panel {
                (Mat4::from_rotation_translation(part.orientation, part.center - car.pos)
                    * translate(-engine_core::LoosePanel::pivot(i)))
                .to_cols_array()
            } else {
                models[0]
            };
        }
        let mut traffic = [[0.; 4]; 5];
        let mut ends = [[0.; 4]; 6];
        let mut sides = [[0.; 4]; 6];
        let circuit = |[left, right]: [bool; 2]| [left as u8 as f32, right as u8 as f32, 0., 0.];
        let mut signals = [[0.; 4]; 6];
        signals[0] = circuit(self.optics.blink);
        let mut glass_origin = [[0.; 4]; 6];
        let mut glass_repeat = [[0.; 4]; 6];
        glass_origin[0] = car.dents.glass_origin;
        glass_repeat[0] = car.dents.glass_repeat;
        ends[0] = car.dents.ends;
        sides[0] = car.dents.sides;
        for (i, d) in self.drivers.iter().enumerate() {
            if (self.time + 0.173 * i as f32).rem_euclid(0.72) < 0.35 {
                signals[i + 1] = circuit(d.indicators());
            }
            ends[i + 1] = d.dents.ends;
            sides[i + 1] = d.dents.sides;
            glass_origin[i + 1] = d.dents.glass_origin;
            glass_repeat[i + 1] = d.dents.glass_repeat;
            traffic[i] = [
                d.s * d.dir / self.vehicle.radius,
                d.brake as u8 as f32,
                d.speed,
                1.,
            ];
            let pitch = (road::elevation(d.s + 1.) - road::elevation(d.s - 1.)) * 0.5 * d.dir;
            models[i + 10] = Mat4::from_rotation_translation(
                Quat::from_rotation_y(-d.yaw()) * Quat::from_rotation_x(pitch),
                d.pos() - car.pos,
            )
            .to_cols_array();
        }
        let snow = car.winter.snow;
        let visible = engine_core::BodySnow::visible;
        let w = self.weather;
        let (sun, radiance) = lighting(w);
        let light = |range| shadow_matrix(car.pos, sun, range, self.shadows).to_cols_array();
        let [r, g, b] = self.color;
        Globals {
            vp: vp.to_cols_array(),
            sky_rays: self.camera.sky_rays(aspect).to_cols_array(),
            near: light(17.),
            far: light(76.),
            eye: self.camera.eye.extend(self.time).to_array(),
            sun: sun.extend(w.day()).to_array(),
            air: [w.fog, w.wind, w.clouds, w.cover],
            climate: [w.precip, w.hour, w.temp, self.lights as u8 as f32],
            paint: [r, g, b, self.lights as u8 as f32],
            car: car.pos.extend(car.damage).to_array(),
            ahead: (car.rot() * Vec3::NEG_Z).extend(car.brake).to_array(),
            prefs: [
                if radiance.direct[3] > 0. {
                    self.shadows as f32
                } else {
                    0.
                },
                self.reflections as u8 as f32,
                if self.textures { 0. } else { 1.7 },
                self.drivers.is_empty() as u8 as f32,
            ],
            models,
            light: radiance,
            lamps: [-1., 1.].map(|side| lamp_projection(car.body(), side).to_cols_array()),
            lamp_state: lamp_state(self),
            chimneys: [[0.; 4]; 12],
            probe_origins: [[0.; 4]; 6],
            wipe: self.wipers.clock(),
            exposure: self.wipers.exposure(),
            arcs: engine_scene::blades::SWEEPS,
            cut: engine_scene::blades::TRACKS.radii,
            rest: engine_scene::blades::TRACKS.rest,
            optics: [
                if self.lights { self.optics.high } else { 0. },
                self.optics.mist,
                self.optics.heat,
                snow.glass_snow(),
            ],
            signals,
            cabin_sources: cabin_sources(self),
            equipment: [
                self.customization.rims as f32,
                self.customization.tint as f32,
                self.customization.tires as f32,
                self.customization.trim as f32,
            ],
            // The depth of compact road spray is scaled separately from
            // fresh powder. Arches and sills saturate long before the roof.
            accumulation: [snow.hood, snow.deck, snow.ends[0], snow.ends[1]].map(visible),
            flanks: [
                visible(snow.sides[0] * 1.17),
                visible(snow.sides[1] * 1.17),
                0.,
                0.,
            ],
            road_spray: snow.spray.map(|d| visible(3.2 * d)),
            reverse_spray: snow.reverse.map(|d| visible(3.2 * d)),
            winter: [
                visible(snow.roof),
                road::bank_scale(w.cover),
                self.optics.dome,
                car.winter.buried,
            ],
            hubs,
            glass_origin,
            glass_repeat,
            rims: car.wheels.map(|w| {
                [
                    w.damage.sector.x,
                    w.damage.sector.y,
                    w.damage.bend,
                    w.damage.flat,
                ]
            }),
            panels: car
                .loose
                .map(|p| p.map_or([0.; 4], |p| (p.center - car.pos).extend(1.).into())),
            fittings: [
                car.loose[0].is_some() as u8 as f32,
                car.loose[1].is_some() as u8 as f32,
                self.optics.lever,
                self.optics.stalk,
            ],
            curve: engine_scene::blades::PROFILE,
            // Offsets are in body space. Travel integrates the changing speed,
            // so braking cannot make beads jump back up the window.
            water: [
                self.time * 0.002 + car.distance * 0.0024,
                -self.time * 0.024,
                self.time * 0.009 + car.distance * 0.0031,
                self.effects as f32,
            ],
            relative_vp: self.camera.relative_matrix(aspect, car.pos).to_cols_array(),
            ends,
            sides,
            impact: car.hit.point.extend(car.hit.age).into(),
            impulse: car.hit.normal.extend(car.hit.strength).into(),
            drift: car.hit.drift.extend(car.hit.rail as u8 as f32).into(),
            scrape: car.scrape_point.extend(car.scrape).into(),
            motion: [car.speed(), car.slip(), car.power, car.steer],
            wheels: std::array::from_fn(|i| {
                let w = car.wheels[i];
                let spray = if w.surface.is_none() && w.normal == 0. {
                    0.
                } else {
                    ((0.24 + w.powder * 12. + w.slip * 0.55) * self.weather.cover.sqrt()
                        + w.powder * 6.)
                        .clamp(0., 1.45)
                };
                self.vehicle.hub(i).extend(spray).to_array()
            }),
            traffic,
            instruments: [
                if imperial { 2.23694 } else { 3.6 },
                self.textures as u8 as f32,
                0.,
                0.,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_depth_is_reversed_and_resolves_close_panels() {
        let camera = View {
            eye: Vec3::new(0., 0., -8192.),
            aim: Vec3::new(0., 0., -8193.),
            fov: 64.,
        };
        let matrix = camera.relative_matrix(16. / 9., camera.eye);
        let z = |distance: f32| matrix.project_point3(Vec3::NEG_Z * distance).z;
        assert!((z(0.045) - 1.).abs() < 1e-5 && z(335.).abs() < 1e-6);
        for d in [0.25, 2., 8., 60., 145.] {
            assert!(z(d) > z(d + 0.0001) && z(d) > 0.);
        }
    }

    #[test]
    fn sky_matches_camera_optics_without_world_position() {
        let mut camera = View {
            eye: Vec3::ZERO,
            aim: Vec3::new(0.125, 0.25, -1.),
            fov: 75.,
        };
        for aspect in [1., 16. / 9., 512. / 192.] {
            let rays = camera.sky_rays(aspect);
            for corner in [Vec3::Z, Vec3::ONE, Vec3::new(-1., 1., 1.)] {
                let dir = rays.transform_vector3(corner);
                let ndc = camera.matrix(aspect).project_point3(camera.eye + dir * 6.);
                assert!(ndc.truncate().distance(corner.truncate()) < 0.002);
            }
            camera.eye += Vec3::new(300., 0., -16384.);
            camera.aim += Vec3::new(300., 0., -16384.);
            assert_eq!(rays, camera.sky_rays(aspect));
        }
    }

    #[test]
    fn light_frusta_follow_both_lenses_under_yaw_pitch_and_roll() {
        let body =
            Quat::from_rotation_y(1.7) * Quat::from_rotation_x(-0.15) * Quat::from_rotation_z(0.08);
        for side in [-1., 1.] {
            let projection = lamp_projection(body, side);
            let lens = Vec3::new(side * 0.655, 0.69, -2.23);
            let ray = Quat::from_rotation_x(-0.052) * Vec3::NEG_Z;
            let project = |distance| projection.project_point3(body * (lens + ray * distance));
            for d in [0.2, 4., 112., 163.] {
                let center = project(d);
                assert!(center.truncate().length() < 0.0001);
                assert!((0.0..1.0).contains(&center.z));
            }
            assert!(project(0.12).z < 0. && project(180.).z > 1.);
        }
    }

    #[test]
    fn sun_and_radiance_are_continuous_across_midnight_and_twilight() {
        for preset in 0..8 {
            let mut last = None;
            for minute in 0..=1440 {
                let w = Weather::new(preset, (minute % 1440) as f32 / 60., 1.);
                let (sun, light) = lighting(w);
                assert!(sun.is_normalized() && sun.y > 0.);
                let values: &[f32] = bytemuck::cast_slice(std::slice::from_ref(&light));
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.));
                if let Some((old_sun, old_light)) = &last {
                    let old: &[f32] = bytemuck::cast_slice(std::slice::from_ref(old_light));
                    assert!(sun.distance(*old_sun) < 0.015);
                    assert!(values.iter().zip(old).all(|(a, b)| (a - b).abs() < 0.11));
                }
                last = Some((sun, light));
            }
        }
    }

    #[test]
    fn shadow_budget_follows_exposed_sun() {
        for (preset, hour, lit) in [
            (0, 12., true),
            (2, 15., true),
            (0, 23., false),
            (7, 12., false),
            (5, 9., false),
        ] {
            let (_, light) = lighting(Weather::new(preset, hour, 1.));
            assert_eq!(light.direct[3] > 0., lit);
        }
    }

    #[test]
    fn shadow_lattice_stays_fixed_until_a_whole_texel_shift() {
        let sun = Vec3::new(0.5, 0.8, -0.61).normalize();
        let right = Vec3::Y.cross(sun).normalize();
        for quality in [1, 2] {
            for range in [17., 76.] {
                let half_size = super::super::gpu::Shadows::resolution(quality) as f32 * 0.5;
                let screen = |shift| {
                    let pos = right * (shift * range / half_size);
                    let m = shadow_matrix(pos, sun, range, quality);
                    m.transform_point3(Vec3::ZERO).x * half_size
                };
                assert!(screen(0.49_f32).abs() < 1e-4);
                assert!((screen(0.51_f32) + 1.).abs() < 1e-4);
                assert!((screen(-0.75_f32) - 1.).abs() < 1e-4);
            }
        }
    }
}
