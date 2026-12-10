//! Small visual effects of the editor: gliding cursor and line band, smooth
//! keyboard scrolling, a glow behind freshly typed text and optional sparks.
//!
//! Positions are kept in "content" units (columns/lines or pixels from the top
//! left of the text), so they stay correct while the view scrolls.

use eframe::egui::{Pos2, Vec2, vec2};
use std::time::Instant;

/// Which effects are on, already combined with the master switch.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectOptions {
    /// Soft cursor blink instead of a hard one.
    pub soft_blink: bool,
    pub glide: bool,
    pub smooth_scroll: bool,
    pub glow: bool,
    /// Spark amount, 0.0 = off.
    pub sparks: f32,
    /// Animation speed multiplier (1.0 = normal).
    pub speed: f32,
}

impl EffectOptions {
    pub fn none() -> Self {
        Self { speed: 1.0, ..Self::default() }
    }

    /// Scales a base duration by the speed setting.
    pub fn time(&self, base: f32) -> f32 {
        base / self.speed.max(0.1)
    }
}

/// A glowing range of freshly typed text.
pub struct Pulse {
    pub line: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub born: Instant,
}

pub struct Spark {
    /// Pixels from the top left of the content.
    pub pos: Pos2,
    pub vel: Vec2,
    pub size: f32,
    pub age: f32,
    pub life: f32,
}

pub struct Fx {
    started: bool,
    last_frame: Instant,
    /// Shown cursor position in (column, line) units.
    pub cursor: Vec2,
    /// Shown line of the current-line band.
    pub band: f32,
    /// Shown scroll offset (the document's `scroll` is the target).
    pub scroll: Vec2,
    pub pulses: Vec<Pulse>,
    pub sparks: Vec<Spark>,
    rng: u32,
}

impl Default for Fx {
    fn default() -> Self {
        Self {
            started: false,
            last_frame: Instant::now(),
            cursor: Vec2::ZERO,
            band: 0.0,
            scroll: Vec2::ZERO,
            pulses: Vec::new(),
            sparks: Vec::new(),
            rng: 0x9E37_79B9,
        }
    }
}

/// Glow lifetime in seconds (before the speed setting).
pub const GLOW_TIME: f32 = 0.55;
const CURSOR_TAU: f32 = 0.035;
const BAND_TAU: f32 = 0.05;
const SCROLL_TAU: f32 = 0.06;
const GRAVITY: f32 = 420.0;
/// Jumps further than this many lines are not animated for the cursor.
const MAX_GLIDE_LINES: f32 = 30.0;

impl Fx {
    /// Seconds since the last frame, kept small after an idle period so the
    /// first animated frame does not jump.
    pub fn frame_dt(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(1.0 / 30.0);
        self.last_frame = now;
        dt
    }

    /// Moves the shown values towards their targets. Returns true while anything moves.
    pub fn step(&mut self, dt: f32, opts: &EffectOptions, cursor: Vec2, band: f32, scroll: Vec2) -> bool {
        if !self.started {
            self.started = true;
            self.cursor = cursor;
            self.band = band;
            self.scroll = scroll;
            return false;
        }
        let mut moving = false;

        let glide = opts.glide && (cursor.y - self.cursor.y).abs() <= MAX_GLIDE_LINES;
        moving |= approach_vec(&mut self.cursor, cursor, dt, opts.time(CURSOR_TAU), glide, 0.01);
        let band_glide = opts.glide && (band - self.band).abs() <= MAX_GLIDE_LINES;
        moving |= approach(&mut self.band, band, dt, opts.time(BAND_TAU), band_glide, 0.01);
        moving |= approach_vec(&mut self.scroll, scroll, dt, opts.time(SCROLL_TAU), opts.smooth_scroll, 0.5);

        let glow_life = opts.time(GLOW_TIME);
        self.pulses.retain(|p| p.born.elapsed().as_secs_f32() < glow_life);
        moving |= !self.pulses.is_empty();

        for spark in &mut self.sparks {
            spark.age += dt;
            spark.vel.y += GRAVITY * dt;
            spark.vel *= 1.0 - 2.0 * dt;
            spark.pos += spark.vel * dt;
        }
        self.sparks.retain(|s| s.age < s.life);
        moving |= !self.sparks.is_empty();
        moving
    }

    pub fn add_pulse(&mut self, line: usize, col_start: usize, col_end: usize) {
        if col_end <= col_start {
            return;
        }
        // Typing next to the last pulse just extends it.
        if let Some(last) = self.pulses.last_mut()
            && last.line == line
            && last.col_end == col_start
            && last.born.elapsed().as_secs_f32() < 0.15
        {
            last.col_end = col_end;
            return;
        }
        self.pulses.push(Pulse { line, col_start, col_end, born: Instant::now() });
        if self.pulses.len() > 64 {
            self.pulses.remove(0);
        }
    }

    /// Throws a few sparks from `at` (content pixels).
    pub fn add_sparks(&mut self, at: Pos2, amount: f32) {
        let count = (1.0 + amount * 5.0).round() as usize;
        for _ in 0..count {
            let vx = self.rand_range(-70.0, 70.0);
            let vy = self.rand_range(-150.0, -40.0);
            let size = self.rand_range(1.0, 2.1);
            let life = self.rand_range(0.35, 0.65);
            self.sparks.push(Spark { pos: at, vel: vec2(vx, vy), size, age: 0.0, life });
        }
        if self.sparks.len() > 300 {
            let extra = self.sparks.len() - 300;
            self.sparks.drain(..extra);
        }
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        // xorshift32: plenty for sparks.
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        lo + (x as f32 / u32::MAX as f32) * (hi - lo)
    }
}

fn approach(value: &mut f32, target: f32, dt: f32, tau: f32, animate: bool, epsilon: f32) -> bool {
    if !animate || tau <= 0.0 || (target - *value).abs() < epsilon {
        *value = target;
        return false;
    }
    *value += (target - *value) * (1.0 - (-dt / tau).exp());
    true
}

fn approach_vec(value: &mut Vec2, target: Vec2, dt: f32, tau: f32, animate: bool, epsilon: f32) -> bool {
    let x = approach(&mut value.x, target.x, dt, tau, animate, epsilon);
    let y = approach(&mut value.y, target.y, dt, tau, animate, epsilon);
    x || y
}

/// Opacity (0..1) of a pulse: a quick fade-in, then an eased fade-out.
pub fn pulse_alpha(pulse: &Pulse, life: f32) -> f32 {
    let t = (pulse.born.elapsed().as_secs_f32() / life).clamp(0.0, 1.0);
    let fade_in = (t / 0.08).min(1.0);
    fade_in * (1.0 - t).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_reach_their_targets() {
        let mut fx = Fx::default();
        let opts = EffectOptions { glide: true, smooth_scroll: true, speed: 1.0, ..EffectOptions::default() };
        fx.step(0.016, &opts, Vec2::ZERO, 0.0, Vec2::ZERO);
        assert!(fx.step(0.016, &opts, vec2(10.0, 2.0), 2.0, vec2(0.0, 400.0)));
        assert!(fx.cursor.x > 0.0 && fx.cursor.x < 10.0);
        for _ in 0..200 {
            fx.step(0.016, &opts, vec2(10.0, 2.0), 2.0, vec2(0.0, 400.0));
        }
        assert_eq!(fx.cursor, vec2(10.0, 2.0));
        assert_eq!(fx.scroll, vec2(0.0, 400.0));
        assert!(!fx.step(0.016, &opts, vec2(10.0, 2.0), 2.0, vec2(0.0, 400.0)));
    }

    #[test]
    fn no_effects_means_instant() {
        let mut fx = Fx::default();
        let opts = EffectOptions::none();
        fx.step(0.016, &opts, Vec2::ZERO, 0.0, Vec2::ZERO);
        assert!(!fx.step(0.016, &opts, vec2(5.0, 9.0), 9.0, vec2(3.0, 300.0)));
        assert_eq!(fx.cursor, vec2(5.0, 9.0));
        assert_eq!(fx.scroll, vec2(3.0, 300.0));
    }

    #[test]
    fn typing_extends_the_last_pulse() {
        let mut fx = Fx::default();
        fx.add_pulse(3, 4, 5);
        fx.add_pulse(3, 5, 6);
        assert_eq!(fx.pulses.len(), 1);
        assert_eq!(fx.pulses[0].col_end, 6);
        fx.add_pulse(7, 0, 1);
        assert_eq!(fx.pulses.len(), 2);
    }
}
