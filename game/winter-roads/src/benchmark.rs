use engine_core::{Car, Controls};
pub const WARMUP: usize = 120;
pub const COUNT: usize = 1200;
#[derive(Default)]
pub struct Benchmark {
    intervals: Vec<f32>,
    cpu: Vec<f32>,
}
fn report(label: &str, data: &mut [f32]) {
    if data.is_empty() {
        return;
    }
    data.sort_unstable_by(f32::total_cmp);
    let at = |q: usize| data[(data.len() - 1) * q / 100];
    let avg = data.iter().sum::<f32>() / (data.len() as f32);
    eprintln!(
        "{label} | n={} | mean {avg:.3} ms | p50 {:.3} | p95 {:.3} | p99 {:.3} | max {:.3}",
        data.len(),
        at(50),
        at(95),
        at(99),
        at(100)
    );
}
impl Benchmark {
    pub fn record(&mut self, interval: f32, logic: f32) {
        self.intervals.push(interval * 1000.);
        self.cpu.push(logic * 1000.);
    }
    pub fn finish(&mut self, renderer: &engine_renderer::Renderer, car: &Car) {
        eprintln!(
            "1280x720 | VSync off | {:.1} m travelled | {:.1} simulated seconds",
            car.distance,
            (WARMUP + COUNT) as f32 / 60.
        );
        report("Frame", &mut self.intervals);
        report("CPU simulation + UI", &mut self.cpu);
        let gpu = renderer.profile();
        let mut rear: Vec<_> = renderer.profile_extra().iter().map(|r| r[1]).collect();
        report("GPU mirrors", &mut rear);
        report("GPU headlamp depth", &mut renderer.profile_lamps().to_vec());
        for (i, label) in ["GPU near shadows", "GPU far shadows", "GPU scene"]
            .iter()
            .enumerate()
        {
            let mut timings: Vec<_> = gpu.iter().map(|sample| sample[i]).collect();
            report(label, &mut timings);
        }
    }
    pub fn controls(car: &Car) -> Controls {
        Controls {
            pedal: ((21. - car.speed()) * 0.38).clamp(0., 1.),
            steer: car.lane_input(),
            tc: true,
            abs: true,
            esp: true,
            ..Default::default()
        }
    }
}
