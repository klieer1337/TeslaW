use super::gpu::buffer;
use std::sync::mpsc::{Receiver, channel};
use wgpu::*;

// The original five slots are contiguous. The independent headlamp atlas
// uses the next pair since it can run with or without the rear camera.
const QUERIES: u32 = 10;
const BYTES: u64 = (QUERIES + 4) as u64 * QUERY_SIZE as u64;
fn written_queries(sun: bool, rear: bool) -> std::ops::Range<u32> {
    let first = if sun { 0 } else { 4 };
    let end = if rear { QUERIES } else { QUERIES - 2 };
    first..end
}

/// At most one sample is pending. Skip profiling frames while the GPU is busy.
pub struct GpuTime {
    set: QuerySet,
    resolve: Buffer,
    read: Buffer,
    pending: Option<Receiver<bool>>,
    discard_pending: bool,
    active: bool,
    frame: usize,
    pub samples: Vec<[f32; 3]>,
    pub extra: Vec<[f32; 2]>,
    pub lamps: Vec<f32>,
    pub display: Vec<f32>,
}
impl GpuTime {
    pub fn new(d: &Device) -> Option<Self> {
        if !d.features().contains(Features::TIMESTAMP_QUERY) {
            return None;
        }
        Some(Self {
            set: d.create_query_set(&QuerySetDescriptor {
                label: Some("Frame times"),
                ty: QueryType::Timestamp,
                count: QUERIES + 4,
            }),
            resolve: buffer(d, 256, BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            read: buffer(d, 256, BufferUsages::MAP_READ),
            pending: None,
            discard_pending: false,
            active: false,
            frame: 0,
            samples: Vec::new(),
            extra: Vec::new(),
            lamps: Vec::new(),
            display: Vec::new(),
        })
    }
    pub fn reset(&mut self) {
        self.samples.clear();
        self.extra.clear();
        self.lamps.clear();
        self.display.clear();
        self.discard_pending = self.pending.is_some();
    }
    pub fn start(&mut self, d: &Device, q: &Queue, capture: bool) {
        if let Some(rx) = &self.pending {
            let _ = d.poll(PollType::Poll);
            if let Ok(ok) = rx.try_recv() {
                if ok {
                    if !self.discard_pending {
                        let data = self.read.slice(..BYTES).get_mapped_range();
                        let vals: &[u64] = bytemuck::cast_slice(&data);
                        let ms = |i: usize| {
                            vals[i + 1].saturating_sub(vals[i]) as f32
                                * q.get_timestamp_period()
                                * 1e-6
                        };
                        if self.samples.len() == 2048 {
                            self.samples.clear();
                            self.extra.clear();
                            self.lamps.clear();
                            self.display.clear();
                        }
                        self.samples.push([ms(0), ms(2), ms(4)]);
                        self.extra.push([ms(6), ms(8)]);
                        self.lamps.push(ms(10));
                        self.display.push(ms(12));
                    }
                    self.read.unmap();
                }
                self.pending = None;
                self.discard_pending = false;
            }
        }
        // Captures repeat the Grade + HUD pass. Never write the same timestamp twice.
        self.active = !capture && self.pending.is_none() && self.frame.is_multiple_of(8);
        self.frame += 1;
    }
    pub fn pass(&self, id: u32) -> Option<RenderPassTimestampWrites<'_>> {
        self.active.then_some(RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(id * 2),
            end_of_pass_write_index: Some(id * 2 + 1),
        })
    }
    pub fn resolve(
        &self,
        e: &mut CommandEncoder,
        sun_shadows: bool,
        rear: bool,
        lamps: bool,
        display: bool,
    ) {
        if self.active {
            let range = written_queries(sun_shadows, rear);
            let size = range.len() as u64 * u64::from(QUERY_SIZE);
            let offset = u64::from(range.start * QUERY_SIZE);
            e.resolve_query_set(&self.set, range, &self.resolve, 0);
            e.clear_buffer(&self.read, 0, Some(BYTES));
            e.copy_buffer_to_buffer(&self.resolve, 0, &self.read, offset, size);
            for (enabled, start) in [(lamps, QUERIES), (display, QUERIES + 2)] {
                if !enabled {
                    continue;
                }
                e.resolve_query_set(&self.set, start..start + 2, &self.resolve, 0);
                e.copy_buffer_to_buffer(
                    &self.resolve,
                    0,
                    &self.read,
                    start as u64 * QUERY_SIZE as u64,
                    2 * QUERY_SIZE as u64,
                );
            }
        }
    }
    pub fn submit(&mut self) {
        if self.active {
            let (tx, rx) = channel();
            self.read.slice(..BYTES).map_async(MapMode::Read, move |r| {
                let _ = tx.send(r.is_ok());
            });
            self.pending = Some(rx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_only_passes_recorded_this_frame() {
        for sun in [false, true] {
            for rear in [false, true] {
                let range = written_queries(sun, rear);
                for (id, enabled) in [sun, sun, true, true, rear].into_iter().enumerate() {
                    for i in [0, 1] {
                        assert_eq!(range.contains(&(2 * id as u32 + i)), enabled);
                    }
                }
            }
        }
    }
}
