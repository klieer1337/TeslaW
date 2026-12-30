use engine_core::Weather;

// Road stations in metres, increasing towards world -Z.
pub const GATES: [f32; 3] = [400., 800., 1200.];
pub const FINISH: f32 = GATES[2];
pub const TARGETS: [(&str, u32); 3] = [("GOLD", 6500), ("SILVER", 7800), ("BRONZE", 10000)];

/// Cumulative times including damage, in hundredths of a second.
pub type Splits = [u32; GATES.len()];

pub struct Sprint {
    pub previous: Option<Splits>,
    pub splits: Splits,
    pub next: usize,
    pub penalty: u32,
    pub save_failed: bool,
    elapsed: f64,
    last_gate: f64,
}

pub fn clock(t: u32) -> String {
    format!("{:02}:{:02}.{:02}", t / 6000, t / 100 % 60, t % 100)
}

pub fn conditions() -> Weather {
    Weather::new(2, 16., 1.)
}

impl Sprint {
    pub fn new(previous: Option<Splits>) -> Self {
        Self {
            previous,
            splits: [0; GATES.len()],
            next: 0,
            penalty: 0,
            save_failed: false,
            elapsed: 0.,
            last_gate: 0.,
        }
    }

    pub fn waiting(&self) -> bool {
        self.elapsed == 0.
    }

    pub fn total(&self) -> u32 {
        (self.elapsed * 100.).round() as u32 + self.penalty
    }

    pub fn new_best(&self) -> bool {
        self.next == GATES.len() && self.previous.is_none_or(|pb| self.total() < pb[2])
    }

    pub fn recent_split(&self) -> Option<usize> {
        self.next
            .checked_sub(1)
            .filter(|_| self.elapsed - self.last_gate < 3.)
    }

    pub fn split_age(&self) -> f32 {
        (self.elapsed - self.last_gate) as f32
    }

    /// Called only on driving frames. A reversal cannot earn another split.
    /// Interpolate the crossing so a long frame does not cost a full frame of time.
    pub fn advance(&mut self, dt: f32, from: f32, to: f32, damage: f32) -> bool {
        let Some(&gate) = GATES.get(self.next) else {
            return false;
        };
        self.penalty = (damage.clamp(0., 1.) * 1000.).round() as u32;
        let start = self.elapsed;
        self.elapsed += f64::from(dt);
        if from < gate && to >= gate {
            self.last_gate = start + f64::from(dt * (gate - from) / (to - from));
            self.splits[self.next] = (self.last_gate * 100.).round() as u32 + self.penalty;
            self.next += 1;
            if self.next == GATES.len() {
                self.elapsed = self.last_gate;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{Definition, Simulation};

    #[test]
    fn nordpass_with_traffic_and_lane_assist() {
        let d = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        for trim in 0..d.trims.len() {
            let mut sim = Simulation::new(d.clone(), conditions());
            let mut run = Sprint::new(None);
            for _ in 0..7200 {
                let from = -sim.car().pos.z;
                let mut input = crate::benchmark::Benchmark::controls(sim.car());
                input.trim = trim;
                let speed = sim
                    .drivers()
                    .into_iter()
                    .filter(|d| d.dir > 0. && d.s > from)
                    .map(|d| d.speed + (d.s - from - 20.) * 0.3)
                    .fold(17., f32::min);
                input.pedal = ((speed - sim.car().speed()) * 0.4).clamp(-1., 1.);
                sim.tick(1. / 60., input, conditions());
                let car = sim.car();
                if run.advance(1. / 60., from, -car.pos.z, car.damage) {
                    break;
                }
            }
            eprintln!(
                "{} | {:?} | penalty {} | s = {}",
                d.trims[trim].name,
                run.splits,
                run.penalty,
                -sim.car().pos.z
            );
            assert!(run.new_best());
            assert_eq!(run.penalty, 0);
            assert!(run.total() <= TARGETS[2].1);
            assert!(run.splits.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    #[test]
    fn gates_use_forward_crossings_and_include_damage_once() {
        let mut run = Sprint::new(Some([20, 40, 100]));
        assert!(run.waiting());
        assert!(!run.advance(0.1, 399., 401., 0.02));
        assert_eq!(run.splits[0], 25);
        assert_eq!(run.recent_split(), Some(0));
        run.advance(0.1, 401., 399., 0.02);
        run.advance(0.1, 399., 401., 0.02);
        assert_eq!(run.next, 1);
        assert_eq!(run.splits[0], 25);
        run.advance(0.1, 797., 800., 0.02);
        assert!(run.advance(0.1, 1199., 1201., 0.03));
        assert!(!run.advance(0.1, 1199., 1201., 0.99));
        assert_eq!(run.splits, [25, 60, 75]);
        assert_eq!(run.total(), 75);
        assert!(run.new_best());
        run.previous = Some(run.splits);
        assert!(!run.new_best());
        assert_eq!(clock(6009), "01:00.09");
    }
}
