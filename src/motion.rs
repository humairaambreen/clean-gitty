//! Tiny motion engine. A `Morph` goes 0 → 1 on a soft spring when opened and
//! eases back 1 → 0 when closed; reversing mid-way continues from where it is.

use std::time::{Duration, Instant};

const OPEN_SECS: f32 = 0.75;
const CLOSE_SECS: f32 = 0.24;

#[derive(Clone, Copy, Debug)]
pub struct Morph {
    from: f32,
    to: f32,
    at: Instant,
}

impl Morph {
    pub fn new(open: bool) -> Self {
        let v = if open { 1. } else { 0. };
        Self { from: v, to: v, at: Instant::now() - Duration::from_secs(5) }
    }

    pub fn set(&mut self, open: bool) {
        let target = if open { 1. } else { 0. };
        if self.to == target {
            return;
        }
        self.from = self.value();
        self.to = target;
        self.at = Instant::now();
    }

    pub fn toggle(&mut self) {
        self.set(!self.is_open())
    }

    pub fn is_open(&self) -> bool {
        self.to > 0.5
    }

    fn elapsed(&self) -> f32 {
        self.at.elapsed().as_secs_f32()
    }

    /// Current position. May overshoot 1.0 slightly while opening.
    pub fn value(&self) -> f32 {
        let t = self.elapsed();
        let e = if self.to > self.from { spring(t) } else { ease_out_cubic((t / CLOSE_SECS).min(1.)) };
        self.from + (self.to - self.from) * e
    }

    pub fn moving(&self) -> bool {
        self.elapsed() < if self.is_open() { OPEN_SECS } else { CLOSE_SECS }
    }

    pub fn visible(&self) -> bool {
        self.is_open() || self.moving()
    }
}

/// Under-damped spring, settles in ~0.7s with a ~2% overshoot.
fn spring(t: f32) -> f32 {
    if t >= OPEN_SECS {
        return 1.;
    }
    let (z, w) = (0.8f32, 20.0f32);
    let wd = w * (1. - z * z).sqrt();
    1. - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
