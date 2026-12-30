use super::{Language, Menu, hud::key};
use crate::{
    settings::Settings,
    sprint::{FINISH, GATES, Splits, Sprint, TARGETS, clock},
    ui::*,
};
use engine_renderer::ui::{Canvas, Color};

fn length(imperial: bool, lang: Language) -> &'static str {
    if imperial {
        lang.pick("0.75 mi", "0,75 мили")
    } else {
        lang.pick("1.2 km", "1,2 км")
    }
}
pub(super) fn garage(best: Option<&Splits>, imperial: bool, lang: Language) -> String {
    let (label, t) = best.map_or(("Gold", TARGETS[0].1), |pb| ("Best", pb[2]));
    format!(
        "{}     {}   {}",
        length(imperial, lang),
        lang.tr(label),
        clock(t)
    )
}
pub(super) fn flag(c: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
    for row in 0..2 {
        for col in 0..4 {
            c.rect(
                [
                    x + (2 * col + row) as f32 * size,
                    y + row as f32 * size,
                    size,
                    size,
                ],
                color,
            );
        }
    }
}

fn delta(c: &mut Canvas, x: f32, y: f32, run: &Sprint, i: usize, lang: Language, opacity: f32) {
    if let Some(pb) = run.previous {
        let diff = i64::from(run.splits[i]) - i64::from(pb[i]);
        let color = match diff.cmp(&0) {
            std::cmp::Ordering::Less => MINT,
            std::cmp::Ordering::Equal => WHITE,
            std::cmp::Ordering::Greater => RED,
        };
        c.text(
            [x, y],
            21.,
            0.,
            true,
            alpha(color, opacity),
            &format!("{:+.2} {}", diff as f64 / 100., lang.pick("s", "с")),
        );
    }
}

fn marker(menu: &Menu, c: &mut Canvas, camera: engine_renderer::View, gate: f32, distance: f32) {
    if !(11.0..110.).contains(&distance) {
        return;
    }
    let target = engine_core::road::point(gate, 0.) + glam::Vec3::Y * 5.;
    let clip = camera.matrix(c.width / c.height) * target.extend(1.);
    if clip.w <= 0. {
        return;
    }
    let x = c.width * (1. + clip.x / clip.w) * 0.5;
    let y = c.height * (1. - clip.y / clip.w) * 0.5;
    if !menu.clear([x - 25., y - 25., 50., 32.])
        || x < 42.
        || x > c.width - 42.
        || y < 50.
        || y > c.height - 140.
    {
        return;
    }
    let opacity = ((distance - 11.) / 10.)
        .min((110. - distance) / 22.)
        .clamp(0., 1.);
    let mut ink = if gate == FINISH { WHITE } else { FOCUS };
    ink[3] = opacity;
    panel(c, [x - 24., y - 25., 48., 22.], 4., alpha(DARK, opacity));
    flag(c, x - 16., y - 18., 4., ink);
    c.strip([[x - 8., y - 3.], [x + 8., y - 3.]], [[x, y + 5.]; 2], ink);
}

fn medal(i: usize) -> (&'static str, Color) {
    [
        ("Gold", AMBER),
        ("Silver", WHITE),
        ("Bronze", rgb(0xeda07b)),
        ("Finish", DIM),
    ][i]
}

pub(super) fn draw(
    menu: &Menu,
    c: &mut Canvas,
    s: &Settings,
    run: &Sprint,
    station: f32,
    camera: engine_renderer::View,
) {
    let lang = s.language;
    let gate = GATES[run.next];
    marker(menu, c, camera, gate, gate - station);
    let remaining = (gate - station).ceil().max(0.);
    let distance = if s.imperial {
        format!("{:.0} {}", remaining * 3.28084, lang.pick("ft", "фт"))
    } else {
        format!("{remaining:.0} {}", lang.pick("m", "м"))
    };
    let label = if gate == FINISH {
        lang.tr("Finish").to_owned()
    } else {
        format!("{} {}", lang.pick("Split", "Сектор"), run.next + 1)
    };
    let [x, y] = menu.timer_position(c.width);
    let extra = if run.waiting() {
        110.
    } else if run.penalty > 0 {
        34.
    } else {
        0.
    };
    panel(c, [x, y, 316., 112. + extra], 8., DARK);
    icon(c, Icon::Flag, x + 28., y + 24., FOCUS);
    c.text(
        [x + 51., y + 13.],
        19.,
        0.,
        true,
        WHITE,
        lang.tr("Nordpass Sprint"),
    );
    c.text(
        [x + 16., y + 37.],
        44.,
        -0.8,
        true,
        WHITE,
        &clock(run.total()),
    );
    c.text([x + 208., y + 35.], SMALL, 0., false, DIM, &label);
    c.text([x + 208., y + 55.], LABEL, 0., true, WHITE, &distance);
    for (i, &end) in GATES.iter().enumerate() {
        let start = if i == 0 { 0. } else { GATES[i - 1] };
        meter(
            c,
            [x + 18. + i as f32 * 95., y + 93., 90., 4.],
            (station - start) / (end - start),
            if i < run.next { MINT } else { FOCUS },
        );
    }
    if run.penalty > 0 {
        c.text(
            [x + 18., y + 108.],
            BODY,
            0.,
            true,
            AMBER,
            &format!(
                "{}    +{:.2} {}",
                lang.pick("Damage penalty", "Штраф за урон"),
                run.penalty as f32 * 0.01,
                lang.pick("s", "с")
            ),
        );
    }
    if run.waiting() {
        for (i, (_, target)) in TARGETS.iter().enumerate() {
            let y = y + 111. + i as f32 * 31.;
            let (name, color) = medal(i);
            panel(c, [x + 19., y + 6., 10., 10.], 5., color);
            c.text([x + 44., y], BODY, 0., false, WHITE, lang.tr(name));
            c.text([x + 194., y], BODY, 0., true, WHITE, &clock(*target));
        }
        let x = (c.width - 468.) * 0.5;
        let Some([x, y]) =
            menu.free_slot([468., 76.], &[[x, c.height - 86.], [x, EDGE], [x, 130.]])
        else {
            return;
        };
        panel(c, [x, y, 468., 76.], RADIUS, DARK);
        let launch = key(s, 0);
        let restart = key(s, 7);
        c.text(
            [x + 20., y + 11.],
            LABEL,
            0.,
            true,
            WHITE,
            &format!(
                "{launch}   {}       {restart}   {}",
                lang.pick("Launch", "Старт"),
                lang.pick("Restart", "Заново")
            ),
        );
        c.text(
            [x + 20., y + 43.],
            19.,
            0.,
            false,
            DIM,
            &format!(
                "{}     {}     {}",
                lang.tr("Light snow"),
                length(s.imperial, lang),
                lang.pick("Damage adds up to 10 s", "За урон до 10 с штрафа")
            ),
        );
    } else if let Some(i) = run.recent_split() {
        let w = if run.previous.is_some() { 304. } else { 196. };
        let x = (c.width - w) * 0.5;
        let Some([x, y]) = menu.free_slot([w, 46.], &[[x, EDGE], [x, c.height - 74.], [x, 153.]])
        else {
            return;
        };
        let age = run.split_age();
        let a = crate::motion::notice(age, 3. - age, crate::motion::FADE);
        panel(c, [x, y, w, 46.], RADIUS, alpha(DARK, a));
        c.text(
            [x + 14., y + 11.],
            BODY,
            0.,
            true,
            alpha(WHITE, a),
            &format!(
                "{} {}   {}",
                lang.pick("Split", "Сектор"),
                i + 1,
                clock(run.splits[i])
            ),
        );
        delta(c, x + 184., y + 11., run, i, lang, a);
    }
}

pub(super) fn results(c: &mut Canvas, x: f32, y: f32, run: &Sprint, lang: Language) {
    let (rank, ink) = medal(
        TARGETS
            .iter()
            .position(|&(_, t)| run.total() <= t)
            .unwrap_or(3),
    );
    icon(c, Icon::Flag, x + 11., y + 129., ink);
    c.text(
        [x + 37., y + 116.],
        LABEL,
        0.,
        true,
        WHITE,
        lang.tr("Nordpass Sprint"),
    );
    c.text(
        [x - 4., y + 144.],
        77.,
        -1.6,
        true,
        WHITE,
        &clock(run.total()),
    );
    c.text([x + 293., y + 175.], 30., -0.3, true, ink, lang.tr(rank));
    let (label, color) = if run.save_failed {
        (
            lang.pick(
                "Session best. Record could not be saved.",
                "Рекорд сессии. Ошибка сохранения.",
            )
            .into(),
            RED,
        )
    } else if run.new_best() {
        (lang.tr("New personal best").into(), MINT)
    } else {
        (
            format!(
                "{}    {}",
                lang.pick("Personal best", "Лучшее время"),
                clock(run.previous.unwrap()[2])
            ),
            DIM,
        )
    };
    c.text([x, y + 232.], BODY, 0., true, color, &label);
    for (i, label) in ["Split 1", "Split 2", "Finish"].iter().enumerate() {
        let v = y + 286. + i as f32 * 42.;
        c.rect([x, v - 9., 391., 1.], LINE);
        c.text([x, v], BODY, 0., false, DIM, lang.tr(label));
        c.text([x + 123., v], BODY, 0., true, WHITE, &clock(run.splits[i]));
        delta(c, x + 286., v, run, i, lang, 1.);
    }
    c.rect([x, y + 403., 391., 1.], LINE);
    c.text(
        [x, y + 420.],
        20.,
        0.,
        false,
        WHITE,
        &format!(
            "{}   {}      {}   +{:.2} {}",
            lang.pick("Drive", "Время"),
            clock(run.total() - run.penalty),
            lang.pick("Damage", "Штраф"),
            run.penalty as f32 * 0.01,
            lang.pick("s", "с")
        ),
    );
    if let Some((i, &(_, t))) = TARGETS
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (_, t))| run.total() > *t)
    {
        let (name, color) = medal(i);
        c.text(
            [x, y + 457.],
            BODY,
            0.,
            true,
            color,
            &format!(
                "{:.2} {} {}",
                (run.total() - t) as f32 * 0.01,
                lang.pick("s to", "с до"),
                lang.pick(name, ["золота", "серебра", "бронзы"][i])
            ),
        );
    }
}
