//! A road strip map with extra width across the four lanes. Lateral distance
//! is compressed near the edge to keep the route in view on long bends.
use super::{center, disk, line, rgb, tint};
use crate::{
    Frame,
    ui::{Canvas, Color},
};
use engine_core::road::{self, Surface};
use glam::Vec2;

const PIN: Vec2 = Vec2::new(980., 505.);
const ALONG: f32 = 1.48;

struct Map {
    station: f32,
    x: f32,
    dir: f32,
}
impl Map {
    fn at(&self, s: f32, x: f32) -> Vec2 {
        let side = 5.1 * (x - self.x) * self.dir;
        PIN + Vec2::new(
            338. * (side / 338.).tanh(),
            (self.station - s) * ALONG * self.dir,
        )
    }
    fn road(&self, y: f32) -> (Vec2, f32) {
        let s = self.station + (PIN.y - y) * self.dir / ALONG;
        (self.at(s, road::center(s)), s)
    }
}

// Stylised contour lines, kept separate from the geographical road projection.
fn contours(c: &mut Canvas, day: f32) {
    let fine = tint(0x24414b, 0xb9d3c7, day);
    let bold = tint(0x2a4b53, 0xa7c8b7, day);
    for (x, y) in [(548., 465.), (1460., 245.)] {
        for j in 1..=16 {
            let r = 27. * j as f32;
            let point = |i: usize| {
                let a = i as f32 * std::f32::consts::PI / 24.;
                let radius = r
                    * (1.
                        + 0.17 * (a * 3. + x * 0.011 + r * 0.003).sin()
                        + 0.065 * (a * 5. + y * 0.007).cos());
                Vec2::new(x + a.cos() * radius, y + a.sin() * radius * 0.82)
            };
            let mut last = point(0);
            for i in 1..=48 {
                let p = point(i);
                if last.x.max(p.x) > 518. && last.x.min(p.x) < 1442. {
                    line(
                        c,
                        last,
                        p,
                        if j % 4 == 0 { 3. } else { 1.7 },
                        if j % 4 == 0 { bold } else { fine },
                    );
                }
                last = p;
            }
        }
    }
}

fn ribbon(c: &mut Canvas, a: Vec2, b: Vec2, w: f32, col: Color) {
    let side = Vec2::X * w * 0.5;
    c.strip(
        [(a - side).into(), (a + side).into()],
        [(b - side).into(), (b + side).into()],
        col,
    );
}

fn pointer(c: &mut Canvas, angle: f32) {
    let point = |x, y| (PIN + Vec2::from_angle(angle).rotate(Vec2::new(x, y))).to_array();
    disk(c, PIN, 58., rgb(0x1265c2));
    disk(c, PIN, 51., rgb(0x2488fc));
    let tip = point(0., -37.);
    let base = point(0., 12.);
    c.strip([tip; 2], [point(-29., 29.), base], rgb(0xffffff));
    c.strip([tip; 2], [base, point(29., 29.)], rgb(0xe0ebff));
}

pub(super) fn paint(c: &mut Canvas, f: &Frame<'_>, day: f32, imperial: bool) {
    let car = f.car;
    let map = Map {
        station: -car.pos.z,
        x: car.pos.x,
        dir: car.road_direction(),
    };
    let ink = tint(0xe1f2f5, 0x143948, day);
    let ocean = tint(0x17313e, 0xd7e9dd, day);
    c.rect([520., 0., 920., 720.], ocean);
    contours(c, day);
    let edge = tint(0x0b1c2a, 0xfaffff, day);
    let roadbed = tint(0x41586e, 0x94aabd, day);
    let route = tint(0x54b1ff, 0x1677ec, day);
    let mut last = map.road(0.).0;
    let mut ice_ahead = None;
    for i in 1..=90 {
        let (p, s) = map.road(i as f32 * 8.);
        let ice = Surface::at(road::point(s, road::INNER), &f.weather) == Surface::Ice;
        let ahead = (s - map.station) * map.dir;
        if ice && (0. ..=240.).contains(&ahead) {
            ice_ahead = Some(ahead);
        }
        ribbon(c, last, p, 96., edge);
        ribbon(c, last, p, 82., roadbed);
        ribbon(
            c,
            last,
            p,
            if ice { 48. } else { 28. },
            if ice { rgb(0xffa029) } else { route },
        );
        last = p;
    }
    for driver in f.drivers {
        let p = map.at(driver.s, driver.pos().x);
        if (110. ..=702.).contains(&p.y) && p.distance_squared(PIN) > 58. * 58. {
            disk(c, p, 16., edge);
            disk(c, p, 11., if driver.brake { rgb(0xff5843) } else { ink });
        }
    }
    let heading = if map.dir > 0. {
        car.yaw
    } else {
        car.yaw - std::f32::consts::PI
    };
    pointer(c, heading);
    // Faded map margin behind the place name.
    let transparent = [ocean[0], ocean[1], ocean[2], 0.];
    c.rect([520., 0., 920., 92.], ocean);
    c.shaded_strip(
        [[520., 92.], [1440., 92.]],
        [[520., 168.], [1440., 168.]],
        [ocean; 2],
        [transparent; 2],
    );
    let mountain = [
        Vec2::new(565., 87.),
        Vec2::new(595., 43.),
        Vec2::new(621., 87.),
        Vec2::new(651., 87.),
        Vec2::new(613., 28.),
        Vec2::new(602., 49.),
    ];
    for pair in mountain.windows(2) {
        line(c, pair[0], pair[1], 7., ink);
    }
    line(c, mountain[0], mountain[2], 7., ink);
    c.text([676., 15.], 80., 0., true, ink, "Nordpass");
    // Compass turns with the map on a U-turn.
    disk(c, Vec2::new(1350., 74.), 49., edge);
    center(
        c,
        1350.,
        39.,
        67.,
        true,
        tint(0xcce8ff, 0x23405c, day),
        if map.dir > 0. { "N" } else { "S" },
    );
    let surface = car
        .surface
        .unwrap_or_else(|| Surface::at(car.pos, &f.weather));
    if let Some(distance) = ice_ahead
        && surface != Surface::Ice
    {
        let warn = rgb(0xffb335);
        disk(c, Vec2::new(1028., 62.), 43., warn);
        disk(c, Vec2::new(1216., 62.), 43., warn);
        c.rect([1028., 19., 188., 86.], warn);
        let (step, units) = if imperial { (3.048, "ft") } else { (5., "m") };
        let amount = (distance / step).round().max(1.) as u32 * if imperial { 10 } else { 5 };
        center(
            c,
            1122.,
            31.,
            56.,
            true,
            rgb(0x231e14),
            &format!("Ice  {amount} {units}"),
        );
    }
    let state = match surface {
        Surface::Asphalt => "Dry",
        Surface::Wet => "Wet",
        Surface::Snow | Surface::Packed => "Snow",
        Surface::Ice => "Ice",
    };
    let accent = if surface == Surface::Ice {
        rgb(0xffa029)
    } else {
        ink
    };
    let label = Vec2::new(598., 644.);
    disk(c, label, 43., edge);
    disk(c, label + Vec2::new(145., 0.), 43., edge);
    c.rect([label.x, label.y - 43., 145., 86.], edge);
    disk(
        c,
        label,
        12.,
        if surface == Surface::Ice {
            accent
        } else {
            route
        },
    );
    c.text([625., 608.], 62., 0., true, accent, state);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_stays_on_pin_and_up_is_direction_of_travel() {
        for dir in [-1., 1.] {
            let map = Map {
                station: 1000.,
                x: -13.,
                dir,
            };
            assert_eq!(map.at(map.station, map.x), PIN);
            assert!(map.at(map.station + 50. * dir, 0.).y < PIN.y);
            assert!(map.at(map.station, map.x + dir).x > PIN.x);
            for y in 0..=720 {
                let p = map.road(y as f32).0;
                assert!((p.y - y as f32).abs() < 0.001);
                assert!((590. ..1370.).contains(&p.x));
            }
        }
    }
}
