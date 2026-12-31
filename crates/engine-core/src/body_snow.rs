//! Surface history of the player's car. All depths are equivalent local
//! millimetres, not a displacement of the render mesh.
use crate::{Weather, Wheel, road::Surface};
use glam::Vec3;

#[derive(Clone, Copy, Default, Debug)]
pub struct BodySnow {
    pub roof: f32,
    pub hood: f32,
    pub deck: f32,
    pub windshield: f32,
    /// Left and right airborne deposition.
    pub sides: [f32; 2],
    /// Leading and trailing faces, in body order (nose, tail).
    pub ends: [f32; 2],
    /// Thrown snow from FL, FR, RL, RR. Retain the direction at pickup
    /// so reversing never teleports a dirty strip across a wheel arch.
    pub spray: [f32; 4],
    pub reverse: [f32; 4],
}

// Exact constant-flux solution for depth' = input - loss * depth.
// exp_m1 avoids cancellation at 240 Hz on a parked car.
fn integrate(depth: &mut f32, input: f32, loss: f32, dt: f32) {
    let delta = (input / loss - *depth) * -(-loss * dt).exp_m1();
    *depth = (*depth + delta).clamp(0., 80.);
}

impl BodySnow {
    pub(crate) fn advance(
        &mut self,
        w: &Weather,
        air: Vec3,
        speed: f32,
        wheels: &[Wheel; 4],
        radius: f32,
        dt: f32,
    ) {
        let fall = w.snow_mm_per_hour() * Weather::HOURS_PER_SECOND;
        let wet = (1. + w.temp / 12.).clamp(0., 1.);
        let thaw = w.temp.clamp(0., 5.) * (0.035 + 0.096 * w.precip);
        let flow = (air.x * air.x + air.z * air.z).min(6400.);
        let wind_loss = flow * 0.000093 * (1. - 0.50 * wet);
        let movement = (speed.abs() / 24.).min(1.5);
        let settling = 0.0006 + thaw;
        integrate(&mut self.roof, fall, settling + wind_loss, dt);
        integrate(
            &mut self.hood,
            fall * 0.91,
            settling + 1.40 * wind_loss + 0.012 * movement,
            dt,
        );
        integrate(&mut self.deck, fall * 0.87, settling + 0.64 * wind_loss, dt);
        // Positive body Z points to the rear. A headwind strikes the nose.
        let head = air.z.clamp(0., 60.);
        integrate(
            &mut self.windshield,
            fall * (0.73 + 0.072 * head),
            settling + 0.014 + 0.82 * wind_loss + thaw,
            dt,
        );
        for i in 0..2 {
            let sign = if i == 0 { 1. } else { -1. };
            let cross = (air.x * sign).clamp(0., 12.);
            let stream = (air.z * sign).clamp(0., 60.);
            let adhesion = 0.42 + 0.58 * wet;
            integrate(
                &mut self.sides[i],
                fall * adhesion * (0.006 + 0.059 * cross),
                settling + 0.013 + 0.30 * wind_loss,
                dt,
            );
            integrate(
                &mut self.ends[i],
                fall * adhesion * (0.022 + 0.046 * stream),
                settling + 0.016 + 0.28 * wind_loss,
                dt,
            );
        }
        let wash = settling + 0.0015 + 0.003 * movement + 0.013 * wind_loss;
        for (i, wheel) in wheels.iter().enumerate() {
            // Compressed tracks still have a thin mobile slurry layer.
            // A stationary wheel, bare asphalt or an airborne tyre throws none.
            let rut = match wheel.surface {
                Some(Surface::Wet | Surface::Packed) => 0.0045 * (w.cover - 0.16).max(0.),
                _ => 0.,
            };
            let loose = if wheel.normal > 0. && w.temp <= 0. {
                (wheel.powder + rut).clamp(0., 0.105)
            } else {
                0.
            };
            let tread = wheel.omega * wheel.loaded_radius(radius);
            let feed = (tread.abs() * 0.78 + speed.abs() * 0.22).min(35.);
            let pickup = feed
                * (loose / (0.008 + loose))
                * (0.009 + 0.009 * wet)
                * (1. + wheel.slip.min(1.) * 0.55)
                * (wheel.normal / 4400.).clamp(0., 1.15);
            let reverse = tread + 0.25 * speed < 0.;
            for (depth, active) in [
                (&mut self.spray[i], !reverse),
                (&mut self.reverse[i], reverse),
            ] {
                let incoming = if active { pickup } else { 0. };
                integrate(depth, incoming, wash + incoming / 12., dt);
            }
        }
    }

    /// Convert equivalent layer depth to the amount visible in the material.
    pub fn visible(mm: f32) -> f32 {
        -(-mm / 10.).exp_m1()
    }
    pub fn glass_snow(&self) -> f32 {
        -(-self.windshield / 2.5).exp_m1()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::STEP;

    fn run(s: &mut BodySnow, w: Weather, speed: f32, wheels: &[Wheel; 4], ticks: usize) {
        for _ in 0..ticks {
            s.advance(
                &w,
                Vec3::new(w.wind, 0., speed + 0.25),
                speed,
                wheels,
                0.3594,
                STEP,
            );
        }
    }

    #[test]
    fn snow_collects_and_sheds_with_wind_and_thaw() {
        let mut s = BodySnow::default();
        let wheels = [Wheel::default(); 4];
        run(&mut s, Weather::new(6, 23., 1.), 0., &wheels, 40 * 240);
        let parked = s.roof;
        assert!(parked > 30. && s.hood < parked && s.deck < parked);
        assert!(s.sides[0] > s.sides[1] * 5. && s.sides[0] < s.hood * 0.25);
        assert_eq!(s.spray, [0.; 4]);
        run(&mut s, Weather::new(7, 12., 1.), 32., &wheels, 20 * 240);
        assert!(s.roof < parked * 0.01 && s.sides[0] < 0.15 && s.glass_snow() < 0.01);
    }

    #[test]
    fn light_snow_builds_gradually_even_on_a_fast_car() {
        let wheels = [Wheel::default(); 4];
        for preset in [2, 3, 4, 6] {
            let w = Weather::new(preset, 14., 1.);
            assert!(
                (Weather::new(preset, 14., 0.5).snow_mm_per_hour() - w.snow_mm_per_hour() * 0.5)
                    .abs()
                    < 0.00001
            );
            for speed in [0., 32., 68.] {
                let mut s = BodySnow::default();
                let mut reference = BodySnow::default();
                for _ in 0..15 {
                    let before = s.roof;
                    run(&mut s, w, speed, &wheels, 240);
                    assert!(
                        s.roof > before
                            && s.roof - before
                                <= w.snow_mm_per_hour() * Weather::HOURS_PER_SECOND + 0.001
                    );
                    reference.advance(
                        &w,
                        Vec3::new(w.wind, 0., speed + 0.25),
                        speed,
                        &wheels,
                        0.3594,
                        1.,
                    );
                }
                assert!(s.roof > 0.1 && s.glass_snow() > 0.15);
                assert!((s.roof - reference.roof).abs() < 0.0001);
                let covered = s.roof;
                run(&mut s, Weather::new(0, 14., 1.), speed, &wheels, 1);
                assert!(s.roof <= covered && s.roof > covered * 0.997);
            }
        }
        let mut clear = BodySnow::default();
        for preset in [0, 1, 5, 7] {
            run(&mut clear, Weather::new(preset, 14., 1.), 22., &wheels, 240);
        }
        run(&mut clear, Weather::new(4, 14., 0.), 22., &wheels, 240);
        assert_eq!(
            (clear.roof, clear.windshield, clear.sides),
            (0., 0., [0.; 2])
        );
    }

    #[test]
    fn dynamic_weather_preserves_old_layers_and_washes_them_off() {
        let wheels = [Wheel::default(); 4];
        let mut sky = Weather::new(0, 14., 1.);
        let mut s = BodySnow::default();
        for preset in [3, 4, 0, 7] {
            let target = Weather::new(preset, 14., 1.);
            for _ in 0..1800 {
                let before = s.roof;
                sky.advance(1. / 60., target);
                run(&mut s, sky, 0., &wheels, 4);
                assert!((s.roof - before).abs() < 0.20);
                assert!(s.roof.is_finite() && s.windshield.is_finite());
            }
            if preset == 0 {
                assert!(s.roof > 28. && s.sides[0] > s.sides[1]);
            }
        }
        // The dynamic transition starts at -7 C and crosses zero about
        // nine seconds later. Check partial melt, then sustained rain.
        assert!(sky.temp > 1.8 && s.roof < 4. && s.windshield < 0.2, "{s:?}");
        run(&mut s, sky, 0., &wheels, 15 * 240);
        assert!(s.roof < 0.2 && s.windshield < 0.01, "{s:?}");
    }

    #[test]
    fn wind_rotates_and_past_deposits_stay_on_the_struck_side() {
        let w = Weather::new(4, 12., 1.);
        let mut s = BodySnow::default();
        for x in [5.6, -5.6] {
            s.advance(&w, Vec3::X * x, 0., &[Wheel::default(); 4], 0.3594, 10.);
            if x > 0. {
                assert!(s.sides[0] > 1. && s.sides[1] < 0.1);
            }
        }
        assert!(s.sides[0] > 0.9 && s.sides[1] > s.sides[0]);
    }

    #[test]
    fn spray_needs_snow_and_a_loaded_moving_tyre() {
        let mut s = BodySnow::default();
        let mut wheels = [Wheel::default(); 4];
        let w = Weather::new(4, 12., 0.);
        wheels[1] = Wheel {
            powder: 0.06,
            normal: 4400.,
            surface: Some(Surface::Packed),
            ..Default::default()
        };
        run(&mut s, w, 0., &wheels, 240);
        assert_eq!(s.spray, [0.; 4]);
        wheels[1].omega = 60.;
        wheels[3] = Wheel {
            normal: 0.,
            ..wheels[1]
        };
        run(&mut s, w, 22., &wheels, 10 * 240);
        let forward = s.spray[1];
        assert!(forward > 1. && s.roof == 0. && s.spray[3] == 0.);
        assert_eq!(s.reverse, [0.; 4]);
        wheels[1].omega = -30.;
        run(&mut s, w, -10., &wheels, 10 * 240);
        assert!(s.reverse[1] > 0.3 && s.spray[1] < forward && s.spray[1] > forward * 0.85);
        run(&mut s, Weather::new(7, 12., 1.), 22., &wheels, 20 * 240);
        assert!(s.spray[1] < 0.05 && s.reverse[1] < 0.05);
    }
}
