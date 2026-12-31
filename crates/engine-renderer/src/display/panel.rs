//! Driver readouts, physical switches and the transient wiper selector.
use super::{
    Canvas, Color, Console, Frame, center, clock, disk, lamp_fault, line, reversing, rgb, speed,
    tint, traffic,
};
use engine_core::WiperMode;
use glam::Vec2;

pub(super) fn card(c: &mut Canvas, [x, y, w, h]: [f32; 4], r: f32, ink: Color) {
    c.rect([x + r, y, w - 2. * r, h], ink);
    for side in [0., 1.] {
        let span = if side == 0. { x } else { x + w - r };
        c.rect([span, y + r, r, h - 2. * r], ink);
        for bottom in [0., 1.] {
            let at = Vec2::new(x + r + (w - 2. * r) * side, y + r + (h - 2. * r) * bottom);
            let edge = |i: usize| {
                let a = std::f32::consts::FRAC_PI_2 * i as f32 / 6.;
                (at + r * Vec2::new(a.cos() * (side * 2. - 1.), a.sin() * (bottom * 2. - 1.)))
                    .into()
            };
            for i in 0..6 {
                c.strip([at.into(); 2], [edge(i), edge(i + 1)], ink);
            }
        }
    }
}

fn stroke(c: &mut Canvas, x: f32, y: f32, pts: &[[f32; 2]], w: f32, color: Color) {
    for pair in pts.windows(2) {
        let at = |p: [f32; 2]| Vec2::new(p[0] + x, p[1] + y);
        line(c, at(pair[0]), at(pair[1]), w, color);
    }
}
fn wheel(c: &mut Canvas, x: f32, y: f32, fg: Color, bg: Color) {
    let p = Vec2::new(x, y);
    disk(c, p, 24., fg);
    disk(c, p, 19., bg);
    disk(c, p, 9., fg);
    for d in [Vec2::Y, Vec2::new(-1., -0.18), Vec2::new(1., -0.18)] {
        line(c, p, p + d * 21., 5., fg);
    }
}
fn navigation(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    c.strip([[x, y - 18.]; 2], [[x - 15., y + 15.], [x, y + 8.]], ink);
    c.strip([[x, y - 18.]; 2], [[x, y + 8.], [x + 15., y + 15.]], ink);
}
pub(super) fn pointer(c: &mut Canvas, x: f32, y: f32, angle: f32) {
    let p = Vec2::new(x, y);
    let at = |x, y| (p + Vec2::from_angle(angle).rotate(Vec2::new(x, y))).to_array();
    for (r, ink) in [(1.15, rgb(0xffffff)), (1., rgb(0xef383f))] {
        let peak = at(0., -37. * r);
        let notch = at(0., 16. * r);
        c.strip([peak; 2], [at(-28. * r, 30. * r), notch], ink);
        c.strip(
            [peak; 2],
            [notch, at(28. * r, 30. * r)],
            if r == 1. { rgb(0xc62432) } else { ink },
        );
    }
}
fn lower_bar(c: &mut Canvas, f: &Frame<'_>, console: Console, imperial: bool) {
    let ink = rgb(0xf5f7fa);
    let dim = rgb(0x9ca5b0);
    let blue = rgb(0x2488ff);
    let y = 672.;
    let bg = rgb(0x141619);
    c.rect([0., traffic::FLOOR, 1440., 720. - traffic::FLOOR], bg);
    // Model 3 silhouette and trip distance.
    stroke(
        c,
        66.,
        y,
        &[
            [-34., 8.],
            [-32., -2.],
            [-19., -6.],
            [-10., -14.],
            [8., -14.],
            [22., -5.],
            [32., -2.],
            [34., 8.],
            [-34., 8.],
        ],
        4.,
        ink,
    );
    for x in [46., 86.] {
        disk(c, Vec2::new(x, y + 8.), 7., ink);
    }
    let trip = if imperial {
        f.car.distance / 1609.344
    } else {
        f.car.distance * 0.001
    };
    let unit = if imperial {
        console.text("mi", "ми")
    } else {
        console.text("km", "км")
    };
    c.text(
        [133., 647.],
        43.,
        0.,
        true,
        ink,
        &format!("{trip:.1} {unit}"),
    );
    // Low/high beam, heater, wipers, lane assistance, navigation, cabin light.
    let lamp = if lamp_fault(f) {
        rgb(0xffac43)
    } else if !f.lights {
        dim
    } else if f.optics.high > 0.5 {
        blue
    } else {
        rgb(0x21de8f)
    };
    disk(c, Vec2::new(413., y), 19., lamp);
    c.rect([393., y - 20., 17., 40.], bg);
    for offset in [-12., 0., 12.] {
        line(
            c,
            Vec2::new(403., y + offset),
            Vec2::new(379., y + offset + if f.optics.high > 0.5 { 0. } else { 6. }),
            4.,
            lamp,
        );
    }
    for (x, heat) in [(526., true), (645., false)] {
        let col = if heat && f.optics.heat > 0.3 {
            rgb(0xff9239)
        } else if !heat && f.wipers.mode() != WiperMode::Off {
            ink
        } else {
            dim
        };
        stroke(
            c,
            x,
            y,
            &[
                [-17., 16.],
                [-26., -12.],
                [-13., -16.],
                [0., -17.],
                [13., -16.],
                [26., -12.],
                [17., 16.],
                [-17., 16.],
            ],
            3.6,
            col,
        );
        if heat {
            for u in [-9., 0., 9.] {
                stroke(
                    c,
                    x + u,
                    y,
                    &[[-1., 11.], [1., 5.], [-1., -1.], [1., -8.]],
                    3.4,
                    col,
                );
            }
        } else {
            stroke(c, x, y, &[[0., 16.], [14., -10.]], 4., col);
        }
    }
    wheel(c, 762., y, if console.assist { blue } else { dim }, bg);
    card(
        c,
        [855., 647., 50., 50.],
        11.,
        if console.page != super::ConsolePage::Map {
            rgb(0x464b54)
        } else {
            blue
        },
    );
    navigation(c, 880., y, ink);
    let bulb = if f.optics.dome > 0.3 {
        rgb(0xffcf79)
    } else {
        dim
    };
    disk(c, Vec2::new(997., y - 5.), 16., bulb);
    disk(c, Vec2::new(997., y - 5.), 12., bg);
    c.rect([989., y + 10., 16., 4.], bulb);
    c.rect([991., y + 18., 12., 4.], bulb);
    let kw = f.car.battery_kw.round() as i32;
    let watts = format!("{} {}", kw, console.text("kW", "кВт"));
    let power = if kw < 0 { rgb(0x36db98) } else { ink };
    let x = 1396. - c.text_width(45., true, &watts);
    c.text([x, 646.], 45., 0., true, power, &watts);
    let x = x - 37.;
    stroke(
        c,
        x,
        y,
        &[[6., -18.], [-9., 2.], [7., 2.], [-6., 18.]],
        5.,
        power,
    );
}

pub(super) fn status(c: &mut Canvas, f: &Frame<'_>, imperial: bool, ink: Color) {
    let temp = if imperial {
        format!("{:.0}°F", f.weather.temp * 1.8 + 32.)
    } else {
        format!("{:.0}°C", f.weather.temp)
    };
    center(c, 1186., 12., 36., true, ink, &clock(f.weather.hour));
    center(c, 1338., 12., 36., true, ink, &temp);
}

fn battery_percent(consumed_wh: f32, recovered_wh: f32) -> u32 {
    // The driving model reports Wh, not a charge limit. Use a nominal 75 kWh trip pack.
    (100. - (consumed_wh - recovered_wh) / 750.)
        .round()
        .clamp(0., 100.) as u32
}
pub(super) fn instruments(
    c: &mut Canvas,
    f: &Frame<'_>,
    imperial: bool,
    day: f32,
    console: Console,
    width: f32,
) {
    let ink = tint(0xf5f6fa, 0x191c20, day);
    let muted = tint(0xa6aab0, 0x737880, day);
    let green = tint(0x1bda8a, 0x009b5f, day);
    let reverse = reversing(f);
    for (i, ch) in ["P", "R", "N", "D"].into_iter().enumerate() {
        let active = if reverse { i == 1 } else { i == 3 };
        center(
            c,
            56. + i as f32 * 41.,
            7.,
            37.,
            active,
            if active { ink } else { muted },
            ch,
        );
    }
    let digits = speed(f.car.speed(), imperial).to_string();
    let end = c.text([36., 26.], 157., -3., true, ink, &digits);
    c.text(
        [end + 14., 108.],
        42.,
        0.,
        false,
        ink,
        if imperial {
            console.text("mph", "ми/ч")
        } else {
            console.text("km/h", "км/ч")
        },
    );
    // A bipolar vertical meter, regeneration below zero.
    let power = f.car.battery_kw;
    let zero = 392.;
    let h = if power >= 0. {
        -(power / 320.).min(1.) * 295.
    } else {
        (-power / 90.).min(1.) * 170.
    };
    c.rect([13., 97., 7., 465.], tint(0x555960, 0xb7bac0, day));
    c.rect(
        [13., zero + h.min(0.), 7., h.abs()],
        if power >= 0. { ink } else { green },
    );
    let charge = battery_percent(f.car.consumed_wh, f.car.recovered_wh);
    let x = width.min(704.) - 88.;
    center(c, x - 64., 8., 35., true, ink, &format!("{charge}%"));
    card(c, [x, 17., 52., 25.], 5., muted);
    c.rect([x + 54., 24., 4., 11.], muted);
    c.rect(
        [x + 3., 20., 46. * charge as f32 / 100., 19.],
        if charge <= 15 { rgb(0xff633d) } else { green },
    );
    if width > 1000. {
        status(c, f, imperial, ink);
    }
    for (i, active) in f.optics.blink.into_iter().enumerate() {
        if active {
            let d = 2. * i as f32 - 1.;
            let x = (width.min(704.) * 0.5) + d * 38.;
            line(
                c,
                Vec2::new(x - d * 17., 28.),
                Vec2::new(x + d * 16., 28.),
                9.,
                green,
            );
            c.strip(
                [[x + d * 25., 28.]; 2],
                [[x + d * 5., 12.], [x + d * 5., 44.]],
                green,
            );
        }
    }
    lower_bar(c, f, console, imperial);
}
pub(super) const WIPER_SLOTS: [(WiperMode, f32, f32); 6] = {
    use WiperMode::*;
    [
        (Off, 799., 139.),
        (Intermittent, 916., 81.),
        (Frequent, 1005., 81.),
        (Slow, 1094., 81.),
        (Fast, 1190., 94.),
        (Auto, 1319., 143.),
    ]
};
pub(super) fn wipers(c: &mut Canvas, mode: WiperMode, day: f32, console: Console) {
    use WiperMode::*;
    let bg = tint(0x25282e, 0xffffff, day);
    let ink = tint(0xf7f8fa, 0x171a20, day);
    card(c, [719., 511., 685., 91.], 22., bg);
    for (item, x, w) in WIPER_SLOTS {
        if item == mode {
            card(c, [x - w / 2., 521., w, 71.], 16., rgb(0x126eed));
        }
        let name = match item {
            Off => console.text("OFF", "Выкл."),
            Auto => console.text("AUTO", "Авто"),
            _ => item.label(),
        };
        center(
            c,
            x,
            534.,
            40.,
            true,
            if item == mode { rgb(0xffffff) } else { ink },
            name,
        );
    }
}
pub(super) fn trip(c: &mut Canvas, f: &Frame<'_>, day: f32, imperial: bool, console: Console) {
    let x = super::SPLIT;
    let ink = tint(0xfafafa, 0x15181c, day);
    let muted = tint(0x9ca5b0, 0x616971, day);
    let border = tint(0x3c4047, 0xdadce0, day);
    let green = tint(0x22da94, 0x01885a, day);
    c.rect(
        [x, 0., 1440. - x, traffic::FLOOR],
        tint(0x212429, 0xffffff, day),
    );
    status(c, f, imperial, ink);
    c.text(
        [x + 45., 64.],
        61.,
        0.,
        true,
        ink,
        console.text("Current trip", "За поездку"),
    );
    let car = f.car;
    let length = car.distance / if imperial { 1609.344 } else { 1000. };
    let unit = if imperial {
        console.text("mi", "ми")
    } else {
        console.text("km", "км")
    };
    let energy = console.text("kWh", "кВт·ч");
    let net = (car.consumed_wh - car.recovered_wh) * 0.001;
    let avg = if length >= 0.1 {
        format!("{:.1} {energy}/100 {unit}", net * 100. / length)
    } else {
        "–".to_owned()
    };
    let values = [
        (
            console.text("Distance", "Пробег"),
            format!("{length:.1} {unit}"),
            ink,
        ),
        (
            console.text("Energy used", "Расход"),
            format!("{:.2} {energy}", car.consumed_wh * 0.001),
            ink,
        ),
        (
            console.text("Recovered", "Рекуперация"),
            format!("{:.2} {energy}", car.recovered_wh * 0.001),
            green,
        ),
        (console.text("Average", "В среднем"), avg, ink),
    ];
    for (i, (label, value, col)) in values.into_iter().enumerate() {
        let y = 166. + i as f32 * 104.;
        c.rect([x + 45., y, 666., 2.], border);
        c.text([x + 45., y + 26.], 39., 0., false, muted, label);
        let size = 43f32.min(398. / c.text_width(1., true, &value));
        c.text(
            [1395. - c.text_width(size, true, &value), y + 23.],
            size,
            0.,
            true,
            col,
            &value,
        );
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn energy_meter_includes_regen_and_never_wraps() {
        assert_eq!(super::battery_percent(7500., 750.), 91);
        assert_eq!(super::battery_percent(96000., 0.), 0);
        assert_eq!(super::battery_percent(10., 200.), 100);
    }
}
