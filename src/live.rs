//! Host-rendered ("live") lighting: the app computes every frame and streams it to
//! the keyboard, instead of the keyboard running one of its stored effects.
//!
//! Effect shapes follow the open-source "AULA F75 Mac Driver" (Itzadetunji/aula-f75-mac-driver).
//! LED index = 6 * column + row, row 0 at the top. That project's no-knob F75 uses 16 columns;
//! this model (the vendor's key map, with the knob) was confirmed on hardware to use 15:
//! Delete, PgUp, PgDn, End and the Right arrow are LEDs 85..89, column 14.

use crate::protocol::{PLANE_LEN, Rgb};

/// LED grid used by the position-based effects.
pub const COLUMNS: usize = 15;
pub const ROWS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveEffect {
    Off,
    Static,
    Breathing,
    Spectrum,
    Wave,
    Custom,
}

impl LiveEffect {
    pub const ALL: [LiveEffect; 6] = [Self::Off, Self::Static, Self::Breathing, Self::Spectrum, Self::Wave, Self::Custom];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Spectrum => "Spectrum",
            Self::Wave => "Wave",
            Self::Custom => "Per-key paint",
        }
    }

    pub fn uses_color(self) -> bool {
        matches!(self, Self::Static | Self::Breathing)
    }

    pub fn uses_speed(self) -> bool {
        matches!(self, Self::Breathing | Self::Spectrum | Self::Wave)
    }

    pub fn uses_brightness(self) -> bool {
        !matches!(self, Self::Off)
    }
}

#[derive(Debug, Clone)]
pub struct LiveState {
    pub effect: LiveEffect,
    pub color: Rgb,
    /// 0..=100
    pub brightness: u8,
    /// 0..=100
    pub speed: u8,
    /// LED index -> colour for `LiveEffect::Custom`.
    pub per_key: [Rgb; PLANE_LEN],
}

impl Default for LiveState {
    fn default() -> Self {
        Self { effect: LiveEffect::Static, color: Rgb(0, 170, 255), brightness: 80, speed: 50, per_key: [Rgb::default(); PLANE_LEN] }
    }
}

fn scale(c: Rgb, f: f32) -> Rgb {
    let s = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
    Rgb(s(c.0), s(c.1), s(c.2))
}

/// HSV (hue in degrees, s and v in 0..=1) to RGB.
pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0);
    let f = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Rgb((f(5.0) * 255.0).round() as u8, (f(3.0) * 255.0).round() as u8, (f(1.0) * 255.0).round() as u8)
}

fn column(led: usize) -> usize {
    led / ROWS
}

/// Render one frame (one colour per LED slot) at time `t` seconds.
pub fn render(state: &LiveState, t: f32) -> [Rgb; PLANE_LEN] {
    let brightness = state.brightness as f32 / 100.0;
    let rate = 0.1 + (state.speed as f32 / 100.0) * 1.9;
    let mut frame = [Rgb::default(); PLANE_LEN];
    match state.effect {
        LiveEffect::Off => {}
        LiveEffect::Static => frame.fill(scale(state.color, brightness)),
        LiveEffect::Breathing => {
            let level = ((t * rate * std::f32::consts::PI).sin() + 1.0) / 2.0;
            frame.fill(scale(state.color, brightness * level));
        }
        LiveEffect::Spectrum => frame.fill(hsv(t * rate * 60.0, 1.0, brightness)),
        LiveEffect::Wave => {
            for (led, px) in frame.iter_mut().enumerate() {
                let x = (column(led) as f32 / (COLUMNS - 1) as f32).min(1.0);
                *px = hsv(x * 360.0 - t * rate * 120.0, 1.0, brightness);
            }
        }
        LiveEffect::Custom => {
            for (px, c) in frame.iter_mut().zip(&state.per_key) {
                *px = scale(*c, brightness);
            }
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(effect: LiveEffect) -> LiveState {
        LiveState { effect, color: Rgb(200, 100, 50), brightness: 50, speed: 50, ..LiveState::default() }
    }

    #[test]
    fn off_is_dark_and_static_scales_by_brightness() {
        assert!(render(&state(LiveEffect::Off), 0.0).iter().all(|c| *c == Rgb::default()));
        let f = render(&state(LiveEffect::Static), 0.0);
        assert!(f.iter().all(|c| *c == Rgb(100, 50, 25)));
    }

    #[test]
    fn breathing_follows_a_sine() {
        let s = state(LiveEffect::Breathing);
        // speed 50 -> rate 1.05; at t = 0 the level is exactly one half
        assert_eq!(render(&s, 0.0)[0], scale(Rgb(200, 100, 50), 0.25));
        let peak_t = 0.5 / 1.05; // sin(pi/2)
        assert_eq!(render(&s, peak_t)[0], scale(Rgb(200, 100, 50), 0.5));
    }

    #[test]
    fn hsv_primaries() {
        assert_eq!(hsv(0.0, 1.0, 1.0), Rgb(255, 0, 0));
        assert_eq!(hsv(120.0, 1.0, 1.0), Rgb(0, 255, 0));
        assert_eq!(hsv(240.0, 1.0, 1.0), Rgb(0, 0, 255));
        assert_eq!(hsv(-120.0, 1.0, 1.0), Rgb(0, 0, 255), "negative hues wrap");
        assert_eq!(hsv(60.0, 0.0, 0.5), Rgb(128, 128, 128));
    }

    #[test]
    fn wave_shifts_with_time_and_position() {
        let mut s = state(LiveEffect::Wave);
        s.brightness = 100;
        let a = render(&s, 0.0);
        assert_ne!(a[0], a[6 * 8], "different columns have different hues");
        assert_ne!(a[0], render(&s, 1.0)[0], "hue moves over time");
    }

    #[test]
    fn custom_uses_per_key_colours() {
        let mut s = state(LiveEffect::Custom);
        s.brightness = 100;
        s.per_key[7] = Rgb(1, 2, 3);
        let f = render(&s, 0.0);
        assert_eq!((f[7], f[8]), (Rgb(1, 2, 3), Rgb::default()));
    }
}
