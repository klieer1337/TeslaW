//! Small, deterministic gameplay systems that sit above the renderer.
//! Keeping these decisions pure makes the driving loop easy to test and keeps
//! presentation changes from leaking into physics.
use engine_core::{Car, Driver, road};
use serde::{Deserialize, Serialize};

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

/// The minimap already indicates closing distance. Only a passing
/// manoeuvre warrants a separate notice.
pub fn nearby_overtake(car: &Car, traffic: &[Driver]) -> bool {
    let direction = car.road_direction();
    let lane = road::offset(car.pos);
    traffic.iter().any(|driver| {
        driver.passing()
            && (3. ..=52.).contains(&((driver.s + car.pos.z) * direction))
            && (lane - driver.offset()).abs() < 2.
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn career_caps_progress_and_keeps_rewards_on_unclean_runs() {
        let mut career = Career::default();
        career.complete_sprint(120, false);
        assert_eq!((career.route_progress, career.credits), (0, 120));
        for _ in 0..10 {
            career.complete_sprint(100, true);
        }
        assert_eq!((career.route_progress, career.upgrades), (3, 3));
        assert_eq!((career.credits, career.deliveries), (1120, 11));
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
    fn slow_or_braking_traffic_does_not_trigger_a_notice() {
        let mut car = Car::spawn(8350.);
        car.vel = car.rot() * glam::Vec3::NEG_Z * 26.;
        let mut ahead = Driver::new(8375., 1., 9.);
        assert!(!nearby_overtake(&car, &[ahead]));
        ahead.brake = true;
        assert!(!nearby_overtake(&car, &[ahead]));
    }
}
