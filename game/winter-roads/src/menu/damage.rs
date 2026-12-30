use super::*;
use engine_core::Car;
use engine_renderer::ui::Color;

fn zone(level: f32, alpha: f32) -> Color {
    if level < 0.012 {
        return super::alpha(DIM, alpha * 0.65);
    }
    let t = (level * 1.65).min(1.);
    super::alpha(mix(AMBER, RED, t), alpha)
}

/// Eight segments in body coordinates, always nose up, including in reverse.
fn outline(c: &mut Canvas, car: &Car, x: f32, y: f32, alpha: f32) {
    let [fl, fr, rl, rr] = car.dents.ends;
    let [lf, lr, rf, rr_side] = car.dents.sides;
    let mut bar = |x0: f32, x1: f32, y0: f32, x2: f32, x3: f32, y1: f32, color: Color| {
        c.strip(
            [[x + x0, y + y0], [x + x1, y + y0]],
            [[x + x2, y + y1], [x + x3, y + y1]],
            color,
        );
    };
    for (sign, front, rear, a, b) in [(-1., fl, rl, lf, lr), (1., fr, rr, rf, rr_side)] {
        let edge = sign * 12.;
        let inner = sign * 8.;
        bar(sign, inner, 0., sign, edge, 6., zone(front, alpha));
        bar(inner, edge, 7., inner, edge, 21., zone(a, alpha));
        bar(inner, edge, 23., inner, edge, 35., zone(b, alpha));
        bar(sign, edge, 36., sign, inner, 41., zone(rear, alpha));
    }
    let glass = super::alpha(DIM, 0.49 * alpha);
    bar(-6., 6., 10., -5., 5., 15., glass);
    bar(-5., 5., 27., -6., 6., 31., glass);
}

pub(super) fn summary(c: &mut Canvas, car: &Car, x: f32, y: f32, opacity: f32, lang: Language) {
    let q = car.hit.local;
    let side = if q.x.abs() < 0.23 {
        ""
    } else if q.x > 0. {
        "right"
    } else {
        "left"
    };
    let end = if q.z.abs() < 1.45 {
        "Side"
    } else if q.z < 0. {
        "Front"
    } else {
        "Rear"
    };
    let side = match side {
        "left" => lang.pick("left", "слева"),
        "right" => lang.pick("right", "справа"),
        _ => "",
    };
    let end = match end {
        "Front" => lang.pick("Front", "Спереди"),
        "Rear" => lang.pick("Rear", "Сзади"),
        _ => lang.pick("Side", "Бок"),
    };
    let tint = if car.damage >= 0.5 { RED } else { AMBER };
    panel(c, [x, y, 244., 68.], RADIUS, alpha(DARK, opacity));
    outline(c, car, x + 30., y + 13., opacity);
    c.text(
        [x + 60., y + 8.],
        BODY,
        0.,
        true,
        alpha(WHITE, opacity),
        &format!("{end} {side}"),
    );
    c.text(
        [x + 60., y + 35.],
        19.,
        0.,
        true,
        alpha(tint, opacity),
        &format!(
            "{}   {:.0}%",
            lang.pick("Damage", "Урон"),
            100. * car.damage
        ),
    );
    c.rect([x + 60., y + 59., 160., 2.], alpha(LINE, opacity));
    c.rect(
        [x + 60., y + 59., 160. * car.damage, 2.],
        alpha(tint, opacity),
    );
}
