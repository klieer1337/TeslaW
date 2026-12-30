use super::{Menu, timing};
use crate::sprint::{GATES, Sprint};
use crate::ui::*;
use engine_core::{
    Car, Driver, Weather,
    road::{self, Surface},
};
use engine_renderer::ui::{Canvas, Color};
use glam::Vec2;

const AHEAD: i32 = 160;
const BEHIND: i32 = 40;
const STEP: i32 = 4;
const CLOSING_SECONDS: f32 = 3.;

/// Keep the road tangent vertical and exaggerate lane width so traffic remains legible.
struct Map {
    anchor: Vec2,
    s: f32,
    dir: f32,
    center: f32,
    slope: f32,
}

impl Map {
    fn at(&self, distance: f32, lane: f32) -> Vec2 {
        let ds = distance * self.dir;
        let dx = road::center(self.s + ds) - self.center - self.slope * ds;
        self.anchor + Vec2::new((dx + lane * 3.25) * self.dir, -distance)
    }
}

fn fade(d: f32, mut color: Color) -> Color {
    let remaining = (AHEAD as f32 - d).min(d + BEHIND as f32);
    color[3] *= (remaining / 24.).clamp(0., 1.);
    color
}

fn band(c: &mut Canvas, map: &Map, a: f32, b: f32, frozen: bool) {
    let start = map.at(a, 0.);
    let end = map.at(b, 0.);
    let edge = if frozen { ICE } else { DIM };
    let fill = if frozen {
        alpha(rgb(0x23577f), 0.94)
    } else {
        alpha(SURFACE, 0.91)
    };
    // Interpolate across a one-pixel rim, including at the ends of the route.
    let mut draw = |xs: [f32; 2], colors: [Color; 2]| {
        c.shaded_strip(
            xs.map(|x| [start.x + x, start.y]),
            xs.map(|x| [end.x + x, end.y]),
            colors.map(|col| fade(a, col)),
            colors.map(|col| fade(b, col)),
        );
    };
    draw([-26., 26.], [fill; 2]);
    draw([-0.65, 0.65], [alpha(edge, 0.8); 2]);
    for sign in [-1., 1.] {
        draw([26. * sign, 27. * sign], [fill, edge]);
        draw([27. * sign, 28. * sign], [edge; 2]);
        draw([28. * sign, 29. * sign], [edge, DARK]);
        draw([29. * sign, 32. * sign], [DARK, [0.; 4]]);
    }
}
fn ice(s: f32, weather: &Weather) -> bool {
    Surface::at(road::point(s, road::INNER), weather) == Surface::Ice
}

// The map samples every four metres. Refine just the first frozen segment
// so the hazard indicator follows the car smoothly in both directions.
fn ice_edge(station: f32, dir: f32, first: f32, weather: &Weather) -> f32 {
    let mut near = (first - STEP as f32).max(0.);
    let mut far = first;
    for _ in 0..6 {
        let mid = (near + far) * 0.5;
        if ice(station + dir * mid, weather) {
            far = mid;
        } else {
            near = mid;
        }
    }
    far
}

/// Estimate time to contact along the road, assuming constant speed and lane.
fn closing_time(car: &Car, traffic: &[Driver]) -> Option<f32> {
    let offset = road::offset(car.pos);
    let dir = car.road_direction();
    traffic
        .iter()
        .filter_map(|d| {
            let ahead = (d.s + car.pos.z) * dir;
            let closing = (d.velocity().z - car.vel.z) * dir;
            if ahead <= 0. || closing <= 1. || (offset - d.offset()).abs() >= 1.85 {
                return None;
            }
            let t = (ahead - 4.58).max(0.) / closing;
            (t <= CLOSING_SECONDS).then_some(t)
        })
        .min_by(f32::total_cmp)
}

fn alert(c: &mut Canvas, x: f32, y: f32, ink: Color, label: &str, proximity: f32) {
    panel(c, [x, y, 188., 39.], RADIUS, DARK);
    icon(
        c,
        if ink == ICE {
            Icon::Snow
        } else {
            Icon::Warning
        },
        x + 22.,
        y + 19.,
        ink,
    );
    c.text([x + 43., y + 8.], 20., 0., true, ink, label);
    meter(c, [x + 12., y + 33., 164., 2.], proximity, ink);
}

fn arrow(c: &mut Canvas, at: Vec2, yaw: f32, size: f32, color: Color) {
    let up = Vec2::new(yaw.sin(), -yaw.cos()) * size;
    let side = up.perp() * 0.72;
    let tip = at + up;
    let base = at - up * 0.72;
    for sign in [-1., 1.] {
        c.strip(
            [(base + side * sign).into(), (at - up * 0.38).into()],
            [tip.into(); 2],
            color,
        );
    }
}

pub(super) fn draw(
    menu: &Menu,
    c: &mut Canvas,
    car: &Car,
    traffic: &[Driver],
    weather: Weather,
    run: Option<&Sprint>,
    settings: &crate::settings::Settings,
) {
    let lang = settings.language;
    let imperial = settings.imperial;
    let s = -car.pos.z;
    let dir = car.road_direction();
    let heading = road::heading(s) + if dir < 0. { std::f32::consts::PI } else { 0. };
    let map = Map {
        anchor: Vec2::new(c.width - 154., c.height - 83.),
        s,
        dir,
        center: road::center(s),
        slope: heading.tan(),
    };
    // Follow the actual bend rather than reserving a fixed 300 px strip beside the cabin screen.
    let visible = menu.keep_clear.is_none()
        || (-BEHIND..=AHEAD).step_by(STEP as usize).all(|station| {
            let p = map.at(station as f32, 0.);
            menu.clear([p.x - 48., p.y - 12., 96., 24.])
        });
    let mut warning = (Surface::at(car.pos, &weather) == Surface::Ice).then_some(0.);
    for i in (-BEHIND..AHEAD).step_by(STEP as usize) {
        let a = i as f32;
        let b = (i + STEP) as f32;
        let frozen = ice(s + dir * (a + b) * 0.5, &weather);
        if a >= 0. && frozen && warning.is_none() {
            warning = Some(ice_edge(s, dir, (a + b) * 0.5, &weather));
        }
        if visible {
            band(c, &map, a, b, frozen);
        }
    }
    if visible {
        // Anchor lane dashes to the world, so they scroll with the car.
        let mut dash = -BEHIND as f32 - (s * dir - BEHIND as f32).rem_euclid(12.);
        while dash < AHEAD as f32 {
            let a = dash.max(-BEHIND as f32);
            let b = (dash + 5.).min(AHEAD as f32);
            if a < b {
                for lane in [-road::LANE_WIDTH, road::LANE_WIDTH] {
                    let dash_edge = |d| {
                        let p = map.at(d, lane);
                        [[p.x - 0.8, p.y], [p.x + 0.8, p.y]]
                    };
                    c.strip(dash_edge(a), dash_edge(b), fade(a, alpha(DIM, 0.68)));
                }
            }
            dash += 12.;
        }
        if let Some(gate) = run.and_then(|r| GATES.get(r.next)) {
            let dist = (gate - s) * dir;
            if (0.0..=AHEAD as f32).contains(&dist) {
                let p = map.at(dist, 0.);
                c.rect([p.x - 30., p.y - 5., 60., 10.], DARK);
                for x in [-28., 0.] {
                    timing::flag(c, p.x + x, p.y - 3.5, 3.5, WHITE);
                }
            }
        }
        for d in traffic {
            let distance = (d.s - s) * dir;
            if (-BEHIND as f32..=AHEAD as f32).contains(&distance) {
                let at = map.at(distance, d.offset());
                let angle = d.yaw() - heading;
                arrow(c, at, angle, 8., fade(distance, DARK));
                arrow(
                    c,
                    at,
                    angle,
                    6.5,
                    fade(distance, if d.brake { RED } else { WHITE }),
                );
            }
        }
        let at = map.at(0., road::offset(car.pos));
        for (size, color) in [(16., DARK), (14., WHITE), (11., BLUE)] {
            arrow(c, at, car.yaw - heading, size, color);
        }
    }
    let x = map.anchor.x - 94.;
    let y = if visible && menu.clear([x, c.height - 335., 188., 84.]) {
        c.height - 292.
    } else {
        153.
    };
    let Some([x, top]) = menu.free_slot(
        [188., 82.],
        &[
            [x, y - 43.],
            [x, 264.],
            [(c.width - 188.) * 0.5, 147.],
            [EDGE, 269.],
        ],
    ) else {
        return;
    };
    let y = top + 43.;
    if let Some(t) = closing_time(car, traffic) {
        alert(
            c,
            x,
            y - if warning.is_some() { 43. } else { 0. },
            RED,
            &format!(
                "{}  {t:.1} {}",
                lang.pick("Closing", "Сближение"),
                lang.pick("s", "с")
            ),
            1. - t / CLOSING_SECONDS,
        );
    }
    if let Some(distance) = warning {
        let label = if distance == 0. {
            lang.tr("On ice").into()
        } else if imperial {
            format!(
                "{}    {:.0} {}",
                lang.pick("Ice", "Лёд"),
                distance * 3.28084,
                lang.pick("ft", "фт")
            )
        } else {
            format!(
                "{}    {distance:.0} {}",
                lang.pick("Ice", "Лёд"),
                lang.pick("m", "м")
            )
        };
        alert(c, x, y, ICE, &label, 1. - distance / AHEAD as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_ice_changes_between_map_samples() {
        let snow = Weather::new(2, 16., 1.);
        for (station, dir, expected) in [
            (660., 1., 37.),
            (660.8, 1., 36.2),
            (767., -1., 37.),
            (766.2, -1., 36.2),
        ] {
            assert!((ice_edge(station, dir, 38., &snow) - expected).abs() < 0.07);
        }
    }

    #[test]
    fn warning_only_for_closing_traffic_in_our_path() {
        let mut car = Car::spawn(250.);
        let lead = Driver::new(264.58, 1., 15.);
        car.vel.z = lead.velocity().z - 5.;
        assert!((closing_time(&car, &[lead]).unwrap() - 2.).abs() < 0.001);
        assert_eq!(
            closing_time(
                &car,
                &[
                    Driver::new(lead.s, -1., lead.speed),
                    Driver::new(230., 1., lead.speed),
                    Driver::new(lead.s, 1., 22.),
                    Driver::new(310., 1., lead.speed),
                ]
            ),
            None
        );
    }

    #[test]
    fn after_a_u_turn_warn_about_the_lane_ahead() {
        let mut car = Car::spawn(250.);
        car.pos = road::point(250., -road::OUTER);
        car.yaw += std::f32::consts::PI;
        let lead = Driver::new(235.42, -1., 15.);
        car.vel.z = lead.velocity().z + 5.;
        assert_eq!(closing_time(&car, &[lead]), None);
        car.pos = road::point(250., -road::INNER);
        assert!((closing_time(&car, &[lead]).unwrap() - 2.).abs() < 0.001);
        assert_eq!(closing_time(&car, &[Driver::new(260., -1., 24.)]), None);
    }

    #[test]
    fn route_follows_weather_and_road_even_behind_start() {
        let snow = Weather::new(2, 16., 1.);
        assert!(ice(705., &snow) && ice(-10., &snow));
        assert!(!ice(660., &snow) && !ice(705., &Weather::new(7, 16., 1.)));
        for s in (0..6400).step_by(5) {
            let s = s as f32;
            for dir in [-1., 1.] {
                let map = Map {
                    s,
                    dir,
                    anchor: Vec2::ZERO,
                    center: road::center(s),
                    slope: road::heading(s).tan(),
                };
                assert!(map.at(0., road::INNER * dir).x > 0.);
                assert!(map.at(AHEAD as f32, 0.).x.abs() < 110.);
            }
        }
    }
}
