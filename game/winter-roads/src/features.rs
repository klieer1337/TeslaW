//! Small, deterministic gameplay systems that sit above the renderer.
//! Keeping these decisions pure makes the driving loop easy to test and keeps
//! presentation changes from leaking into physics.
use engine_core::{Car, Driver, Weather, Wipers, road};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RouteSection {
    #[default]
    Village,
    Summit,
    Tunnel,
    Lake,
}

impl RouteSection {
    #[allow(dead_code)]
    pub fn from_station(station: f32) -> Self {
        match station.rem_euclid(1_200.) {
            0.0..=269. => Self::Village,
            270.0..=569. => Self::Summit,
            570.0..=839. => Self::Tunnel,
            _ => Self::Lake,
        }
    }

    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Self::Village => ("Pine village", "Сосновый посёлок"),
            Self::Summit => ("North pass", "Северный перевал"),
            Self::Tunnel => ("Ice tunnel", "Ледяной тоннель"),
            Self::Lake => ("Frozen lake", "Замёрзшее озеро"),
        }
    }
}

/// A compact save-safe career record. It is intentionally independent from
/// the menu so a profile can be migrated without changing the route UI.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Career {
    pub credits: u32,
    pub reputation: u16,
    pub deliveries: u32,
    pub route_progress: u8,
    pub upgrades: u8,
}

impl Career {
    pub fn route_section(&self) -> RouteSection {
        match self.route_progress.min(3) {
            0 => RouteSection::Village,
            1 => RouteSection::Summit,
            2 => RouteSection::Tunnel,
            _ => RouteSection::Lake,
        }
    }

    pub fn complete_sprint(&mut self, reward: u32, clean: bool) {
        self.credits = self.credits.saturating_add(reward);
        self.reputation = self.reputation.saturating_add(if clean { 8 } else { 3 });
        self.deliveries = self.deliveries.saturating_add(1);
        if clean && self.route_progress < 3 {
            self.route_progress += 1;
        }
        if self.reputation >= 40 && self.upgrades < 3 {
            self.upgrades += 1;
        }
    }
}

pub fn career_reward(seconds: f32, damage: f32, new_best: bool) -> u32 {
    let pace = (1_050. - seconds.max(0.) * 10.).clamp(120., 1_050.);
    let clean = (1. - damage.clamp(0., 1.)) * 220.;
    let record = if new_best { 180. } else { 0. };
    (pace + clean + record).round() as u32
}

/// Turn the existing physically based weather into a driver-assistance
/// decision. The manual override remains available from the headlight key.
pub fn wants_headlights(weather: Weather, speed: f32, traffic: &[Driver]) -> bool {
    let darkness = weather.day() < 0.44;
    let low_visibility = weather.fog > 0.012 || weather.precip > 0.09 || weather.clouds > 0.93;
    let fast_run = speed.abs() > 25. && weather.day() < 0.68;
    let traffic = traffic.iter().any(|driver| {
        let distance = (driver.s + 0.).abs();
        distance < 45. && driver.brake
    });
    darkness || low_visibility || fast_run || traffic
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visibility {
    pub clarity: f32,
    pub defrost: bool,
}

pub fn cabin_visibility(weather: Weather, speed: f32, wipers: Wipers) -> Visibility {
    let wet = (weather.precip * 0.72 + weather.fog * 8.).clamp(0., 0.82);
    let airflow = (speed.abs() / 42.).clamp(0., 0.22);
    let cleared = if wipers.moving() || wipers.mode() == engine_core::WiperMode::Fast {
        0.18
    } else {
        0.
    };
    let clarity = (1. - wet + airflow + cleared).clamp(0.35, 1.);
    Visibility {
        clarity,
        defrost: weather.temp < -3. && wet > 0.19 && clarity < 0.83,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrafficAlert {
    Closing,
    Overtaking,
}

impl TrafficAlert {
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Closing => ("Traffic", "Медленный трафик"),
            Self::Overtaking => ("Passing", "Обгон рядом"),
        }
    }
}

/// A lightweight alert layer complements the map's precise closing-time
/// warning. It only fires for a vehicle in the player's lane and in front.
pub fn traffic_alert(car: &Car, traffic: &[Driver]) -> Option<TrafficAlert> {
    let direction = car.road_direction();
    let lane = road::offset(car.pos);
    traffic
        .iter()
        .filter_map(|driver| {
            let ahead = (driver.s + car.pos.z) * direction;
            let same_lane = (lane - driver.offset()).abs() < 2.0;
            if !(3. ..=52.).contains(&ahead) || !same_lane {
                return None;
            }
            if driver.passing() {
                Some((ahead, TrafficAlert::Overtaking))
            } else if driver.brake || driver.speed + 3. < car.speed().abs() {
                Some((ahead, TrafficAlert::Closing))
            } else {
                None
            }
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, alert)| alert)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_sections_are_stable_across_a_loop() {
        assert_eq!(RouteSection::from_station(40.), RouteSection::Village);
        assert_eq!(RouteSection::from_station(400.), RouteSection::Summit);
        assert_eq!(RouteSection::from_station(700.), RouteSection::Tunnel);
        assert_eq!(RouteSection::from_station(1_080.), RouteSection::Lake);
        assert_eq!(RouteSection::from_station(1_240.), RouteSection::Village);
    }

    #[test]
    fn clean_career_run_unlocks_the_next_route_chapter() {
        let mut career = Career::default();
        career.complete_sprint(500, true);
        assert_eq!(career.deliveries, 1);
        assert_eq!(career.route_progress, 1);
        assert!(career.credits >= 500);
    }

    #[test]
    fn storm_and_darkness_request_lights() {
        let storm = Weather::new(4, 23., 1.);
        assert!(wants_headlights(storm, 28., &[]));
        let noon = Weather::new(0, 12., 1.);
        assert!(!wants_headlights(noon, 8., &[]));
    }

    #[test]
    fn wipers_restore_cabin_clarity() {
        let storm = Weather::new(4, 16., 1.);
        let off = cabin_visibility(storm, 0., Wipers::default());
        let mut wipers = Wipers::default();
        wipers.cycle();
        wipers.advance(0.2, storm, 30.);
        let moving = cabin_visibility(storm, 30., wipers);
        assert!(moving.clarity >= off.clarity);
    }
}
