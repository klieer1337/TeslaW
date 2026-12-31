//! A road strip map with extra width across the four lanes. Lateral distance
//! is compressed near the edge to keep the route in view on long bends.
use super::{Console, SPLIT, center, disk, line, panel, rgb, tint};
use crate::{
    Frame,
    ui::{Canvas, Color},
};
use engine_core::road::{self, Surface};
use glam::Vec2;

const PIN: Vec2 = Vec2::new(1062., 409.);
const ALONG: f32 = 1.31;

struct Map {
    station: f32,
    x: f32,
    dir: f32,
}
impl Map {
    fn at(&self, s: f32, x: f32) -> Vec2 {
        let side = 4.15 * (x - self.x) * self.dir;
        PIN + Vec2::new(
            262. * (side / 262.).tanh(),
            (self.station - s) * ALONG * self.dir,
        )
    }
    fn road(&self, y: f32) -> (Vec2, f32) {
        let s = self.station + (PIN.y - y) * self.dir / ALONG;
        (self.at(s, road::center(s)), s)
    }
}

// Stylised valley edges follow the same world station as the centreline.
fn valley(c: &mut Canvas, map: &Map, day: f32) {
    let cliff = tint(0x24352f, 0xbcd9c2, day);
    let wood = tint(0x243f37, 0xa9d2b1, day);
    let fine = tint(0x385449, 0x91bd9f, day);
    for side in [-1., 1.] {
        let sample = |i: i32| {
            let y = i as f32 * 7.;
            let s = map.station + (PIN.y - y) * map.dir / ALONG;
            let u = side * map.dir;
            let bend = road::center(s);
            let edge = map.at(s, bend + u * 28.);
            let jitter = 41. * (s * 0.027 + u).sin()
                + 15. * (s * 0.059 + 5. * u).cos()
                + 3. * (s * 0.095).sin();
            let x = (edge.x + side * (45. + jitter)).clamp(SPLIT + 6., 1434.);
            Vec2::new(x, y)
        };
        let mut last = sample(0);
        let edge = if side > 0. { 1440. } else { SPLIT };
        for i in 1..=90 {
            let b = sample(i);
            c.strip(
                [last.into(), [edge, last.y]],
                [b.into(), [edge, b.y]],
                cliff,
            );
            let mut prev = last;
            let mut next = b;
            for k in 1..=7 {
                let delta = |at: Vec2| {
                    Vec2::new(
                        (at.x
                            + side
                                * (39.
                                    + 11.
                                        * ((map.station + (PIN.y - at.y) * map.dir / ALONG)
                                            * 0.024
                                            + side * map.dir
                                            + k as f32)
                                            .sin()))
                        .clamp(SPLIT + 1., 1439.),
                        at.y,
                    )
                };
                prev = delta(prev);
                next = delta(next);
                if (prev.x - edge).abs() < 2. && (next.x - edge).abs() < 2. {
                    break;
                }
                if k == 1 {
                    c.strip(
                        [prev.into(), [edge, prev.y]],
                        [next.into(), [edge, next.y]],
                        wood,
                    );
                }
                line(c, prev, next, 1.8, fine);
            }
            last = b;
        }
    }
    // Real chalet tiles, identified by their roadside lamp.
    let size = engine_scene::SIZE as f32;
    let base = (map.station / size).floor() as i32;
    let roof = tint(0x52575d, 0xc0c1ba, day);
    let wall = tint(0x34383e, 0xe9e9e3, day);
    for id in base - 8..=8 + base {
        let s = id as f32 * size + 23.;
        for side in [-1., 1.] {
            if engine_scene::roadside_bulb(s, side).is_some() {
                let p = map.at(s, road::center(s) + side * 24.);
                if (5. ..625.).contains(&p.y) {
                    c.rect([p.x - 16., p.y - 9., 32., 18.], wall);
                    c.rect([p.x - 14., p.y - 7., 28., 14.], roof);
                }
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

pub(super) fn paint(c: &mut Canvas, f: &Frame<'_>, day: f32, imperial: bool, console: Console) {
    let car = f.car;
    let map = Map {
        station: -car.pos.z,
        x: car.pos.x,
        dir: car.road_direction(),
    };
    let ink = tint(0xf1f3f5, 0x22262b, day);
    let paper = tint(0x25282c, 0xffffff, day);
    let ground = tint(0x303638, 0xe9ede4, day);
    c.rect([SPLIT, 0., 1440. - SPLIT, 625.], ground);
    valley(c, &map, day);
    let edge = tint(0x1b2025, 0xc2c5bd, day);
    let roadbed = tint(0x51555a, 0xffffff, day);
    let route = tint(0x3592ff, 0x237df7, day);
    let mut last = map.road(0.).0;
    let mut ice_ahead = None;
    let lane = road::nearest_lane(road::offset(car.pos));
    for i in 1..=90 {
        let (p, s) = map.road(i as f32 * 7.);
        let ice = Surface::at(road::point(s, lane), &f.weather) == Surface::Ice;
        let ahead = (s - map.station) * map.dir;
        if ice && (0. ..=240.).contains(&ahead) {
            ice_ahead = Some(ahead);
        }
        ribbon(c, last, p, 58., edge);
        ribbon(c, last, p, 53., roadbed);
        ribbon(
            c,
            last,
            p,
            23.,
            if ice {
                rgb(0xff9825)
            } else if ahead > 0. {
                route
            } else {
                tint(0x777e85, 0xb0becb, day)
            },
        );
        last = p;
    }
    let heading = if map.dir > 0. {
        car.yaw
    } else {
        car.yaw - std::f32::consts::PI
    };
    panel::pointer(c, PIN.x, PIN.y, heading);
    let mut transparent = paper;
    transparent[3] = 0.;
    c.shaded_strip(
        [[SPLIT, 0.], [1440., 0.]],
        [[SPLIT, 102.], [1440., 102.]],
        [paper; 2],
        [transparent; 2],
    );
    panel::status(c, f, imperial, ink);
    let x = SPLIT + 29.;
    let shadow = [0.02, 0.05, 0.09, 0.13];
    panel::card(c, [x, 34., 354., 94.], 20., shadow);
    panel::card(c, [x, 29., 354., 94.], 20., paper);
    let a = Vec2::new(x + 45., 76.);
    line(c, a + Vec2::Y * 21., a - Vec2::Y * 21., 6., route);
    for side in [-1., 1.] {
        line(
            c,
            a - Vec2::Y * 22.,
            a + Vec2::new(side * 17., -3.),
            6.,
            route,
        );
    }
    c.text([x + 88., 48.], 49., 0., true, ink, "Nordpass");
    let compass = Vec2::new(1370., 121.);
    disk(c, compass + Vec2::Y * 4., 39., shadow);
    disk(c, compass, 39., paper);
    center(
        c,
        compass.x,
        96.,
        43.,
        true,
        ink,
        if map.dir > 0. { "N" } else { "S" },
    );
    let surface = car
        .surface
        .unwrap_or_else(|| Surface::at(car.pos, &f.weather));
    let state = match surface {
        Surface::Asphalt => console.text("Dry", "Сухо"),
        Surface::Wet => console.text("Wet", "Мокро"),
        Surface::Snow | Surface::Packed => console.text("Snow", "Снег"),
        Surface::Ice => console.text("Ice", "Лёд"),
    };
    let label = if let Some(distance) = ice_ahead
        && surface != Surface::Ice
    {
        let (step, units) = if imperial {
            (3.048, console.text("ft", "фт"))
        } else {
            (5., console.text("m", "м"))
        };
        let amount = (distance / step).round().max(1.) as u32 * if imperial { 10 } else { 5 };
        format!("{}  {amount} {units}", console.text("Ice", "Лёд"))
    } else {
        state.to_owned()
    };
    let accent = if surface == Surface::Ice || ice_ahead.is_some() {
        rgb(0xff9825)
    } else {
        route
    };
    let size = 38.;
    let w = c.text_width(size, true, &label) + 81.;
    panel::card(c, [x, 534., w, 66.], 17., shadow);
    panel::card(c, [x, 530., w, 66.], 17., paper);
    disk(c, Vec2::new(x + 29., 563.), 9., accent);
    c.text([x + 53., 540.], size, 0., true, ink, &label);
    let length = if imperial { 100. * 0.3048 } else { 25. } * ALONG;
    c.rect([1385. - length, 587., length, 4.], ink);
    for xx in [1385. - length, 1385.] {
        c.rect([xx, 578., 3., 12.], ink);
    }
    center(
        c,
        1385. - length / 2.,
        542.,
        29.,
        true,
        ink,
        if imperial {
            console.text("100 ft", "100 фт")
        } else {
            console.text("25 m", "25 м")
        },
    );
    c.rect([SPLIT, 0., 2., 625.], shadow);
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
