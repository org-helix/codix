//! Motion, after Dusk DS (`guidelines/motion-and-interactions.md`):
//! - two tempos: 150 ms for state changes (fills, colours, opacity), 200 ms for panels
//!   and chevrons; entrances take 900 ms on the signature decelerating curve;
//! - no bounce and no overshoot;
//! - everything is instant when animations are off (View menu, or the system's own
//!   "show animations" setting, the desktop equivalent of `prefers-reduced-motion`).
//!
//! egui repaints only while an animation runs: when nothing moves, nothing is drawn.

use eframe::egui::{self, Id, Rangef, style::ScrollAnimation};
use std::sync::atomic::{AtomicBool, Ordering};

/// Colours, fills, opacity (Dusk `--motion-duration-fast`).
pub const FAST: f32 = 0.15;
/// Panels sliding in and out, chevrons turning (Dusk `--motion-duration-tooltip`).
pub const PANEL: f32 = 0.2;
/// The text cursor gliding to its new place. Dusk: extrapolated (no editor in Dusk).
pub const CARET: f32 = 0.09;
/// Entrances (Dusk `--motion-duration-entrance`).
pub const ENTRANCE: f32 = 0.9;
/// Delay between the elements of a cascade (Dusk `--motion-stagger`).
pub const STAGGER: f32 = 0.08;
/// Distance an entering element rises from (Dusk `--motion-distance-rise`).
pub const RISE: f32 = 14.0;

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Turn animations on or off, including egui's own (panels, scrolling).
pub fn set_enabled(ctx: &egui::Context, on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    ctx.all_styles_mut(apply_style);
}

/// egui's animation settings for the current choice. Called by the theme too.
pub fn apply_style(style: &mut egui::Style) {
    style.animation_time = time(PANEL);
    style.scroll_animation = if enabled() {
        ScrollAnimation {
            points_per_second: 2500.0,
            duration: Rangef::new(0.08, 0.2),
        }
    } else {
        ScrollAnimation::none()
    };
}

/// `secs`, or zero when animations are off.
pub fn time(secs: f32) -> f32 {
    if enabled() { secs } else { 0.0 }
}

/// Whether the system asks for animations. Windows: "Show animations in Windows"
/// (Settings → Accessibility → Visual effects). Other systems: yes.
pub fn system_allows_motion() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(
                action: u32,
                param: u32,
                value: *mut std::ffi::c_void,
                win_ini: u32,
            ) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut on: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer given.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0)
        };
        ok == 0 || on != 0
    }
    #[cfg(not(windows))]
    {
        true
    }
}

// ── Curves ─────────────────────────────────────────────────────────────────

/// CSS `cubic-bezier(x1, y1, x2, y2)` at `t` (0..=1).
fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let curve = |a: f32, b: f32, s: f32| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    // Find s such that x(s) = t (x is increasing on 0..1), by bisection.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, (lo + hi) / 2.0)
}

/// State changes: Dusk `--motion-easing-standard`, `cubic-bezier(.4, 0, .2, 1)`.
pub fn standard(t: f32) -> f32 {
    cubic_bezier(0.4, 0.0, 0.2, 1.0, t)
}

/// What enters: Dusk `--motion-easing-entrance`, `cubic-bezier(.2, .7, .2, 1)`.
pub fn entrance(t: f32) -> f32 {
    cubic_bezier(0.2, 0.7, 0.2, 1.0, t)
}

// ── Animated values ────────────────────────────────────────────────────────

/// 0 → 1 while `on` becomes true (1 → 0 when it becomes false), eased.
pub fn fade(ctx: &egui::Context, id: Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, time(secs), standard)
}

#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    to: f32,
    start: f64,
}

/// A value moving smoothly to `target`: each new target starts a glide from where the
/// value is now, eased with the standard curve. `snap` jumps there at once.
pub fn glide(ctx: &egui::Context, id: Id, target: f32, secs: f32, snap: bool) -> f32 {
    let now = ctx.input(|i| i.time);
    let secs = time(secs);
    let mut g = ctx.data_mut(|d| {
        *d.get_temp_mut_or_insert_with(id, || Glide {
            from: target,
            to: target,
            start: now,
        })
    });
    let at = |g: &Glide| {
        // A glide with nowhere to go is done (and must not keep the UI repainting).
        let p = if secs <= 0.0 || g.from == g.to {
            1.0
        } else {
            ((now - g.start) as f32 / secs).clamp(0.0, 1.0)
        };
        (g.from + (g.to - g.from) * standard(p), p)
    };
    if snap || secs <= 0.0 {
        g = Glide {
            from: target,
            to: target,
            start: now,
        };
    } else if g.to != target {
        g = Glide {
            from: at(&g).0,
            to: target,
            start: now,
        };
    }
    ctx.data_mut(|d| d.insert_temp(id, g));
    let (value, p) = at(&g);
    if p < 1.0 {
        ctx.request_repaint();
    }
    value
}

/// Eased progress (0 → 1) of an entrance that began at `start` (seconds, `ctx` time)
/// after `delay`; keeps repainting until it is done.
pub fn entering(ctx: &egui::Context, start: f64, delay: f32, secs: f32) -> f32 {
    let secs = time(secs);
    if secs <= 0.0 {
        return 1.0;
    }
    let elapsed = (ctx.input(|i| i.time) - start) as f32 - delay;
    let p = (elapsed / secs).clamp(0.0, 1.0);
    if p < 1.0 {
        ctx.request_repaint();
    }
    entrance(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_zero_end_at_one_and_never_overshoot() {
        for curve in [standard, entrance] {
            assert!(curve(0.0).abs() < 1e-3);
            assert!((curve(1.0) - 1.0).abs() < 1e-3);
            let mut last = 0.0;
            for i in 0..=100 {
                let v = curve(i as f32 / 100.0);
                assert!((0.0..=1.0 + 1e-4).contains(&v), "overshoot: {v}");
                assert!(v + 1e-4 >= last, "not monotonic");
                last = v;
            }
        }
        // The entrance curve decelerates: most of the way is covered early.
        assert!(entrance(0.3) > 0.6);
    }

    #[test]
    fn everything_is_instant_when_animations_are_off() {
        let ctx = egui::Context::default();
        set_enabled(&ctx, false);
        assert_eq!(time(FAST), 0.0);
        let id = Id::unique("test-glide");
        glide(&ctx, id, 0.0, CARET, false);
        assert_eq!(glide(&ctx, id, 10.0, CARET, false), 10.0);
        assert_eq!(entering(&ctx, 0.0, 0.0, ENTRANCE), 1.0);
        set_enabled(&ctx, true);
        assert_eq!(time(FAST), FAST);
    }

    #[test]
    fn a_snapped_or_still_glide_does_not_ask_for_frames() {
        let ctx = egui::Context::default();
        // egui asks for two frames by itself at startup; check the third.
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let id = Id::unique("test-still");
                for _ in 0..3 {
                    assert_eq!(glide(ui.ctx(), id, 5.0, CARET, true), 5.0);
                    assert_eq!(glide(ui.ctx(), id, 5.0, CARET, false), 5.0);
                }
            });
            out.textures_delta.clear();
        }
        assert!(
            !ctx.has_requested_repaint(),
            "a still value keeps the UI repainting"
        );
    }
}
