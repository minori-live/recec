//! Speaker switch -> integrated samples, AC coupling and a simple RC low pass.
use crate::board::CPU_HZ;
use alloc::{collections::VecDeque, vec::Vec};
pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Default)]
pub struct Speaker {
    high: bool,
    enabled: bool,
    phase: u32,
    area: u32,
    dc: f32,
    filtered: f32,
    samples: VecDeque<f32>,
    edges: u64,
}
impl Speaker {
    pub fn enable(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.samples.clear();
        self.phase = 0;
        self.area = 0;
        self.dc = if self.high { 1.0 } else { 0.0 };
        self.filtered = 0.0;
    }
    pub fn edges(&self) -> u64 {
        self.edges
    }
    pub(crate) fn toggle(&mut self) {
        self.high = !self.high;
        self.edges += 1;
    }
    pub(crate) fn tick(&mut self) {
        if !self.enabled {
            return;
        }
        let fraction = SAMPLE_RATE.min(CPU_HZ - self.phase);
        if self.high {
            self.area += fraction;
        }
        self.phase += SAMPLE_RATE;
        if self.phase >= CPU_HZ {
            self.phase -= CPU_HZ;
            let level = self.area as f32 / CPU_HZ as f32;
            self.area = if self.high { self.phase } else { 0 };
            self.dc += 0.0104 * (level - self.dc);
            self.filtered += 0.46 * (level - self.dc - self.filtered);
            if self.samples.len() >= SAMPLE_RATE as usize / 2 {
                self.samples.pop_front();
            }
            self.samples.push_back(self.filtered);
        }
    }
    pub fn drain(&mut self) -> Vec<f32> {
        self.samples.drain(..).collect()
    }
}
