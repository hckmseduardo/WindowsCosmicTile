//! Portable frame interpolation for tiling and restore. Coordinates stay rectangular:
//! DWM still composites each HWND as a box, so this only eases the frames CosmicTile
//! already computes.
use crate::core::Rect;
use std::time::Duration;

/// Matches the video's expand/settle window as closely as still frames allow.
pub const TILE_DURATION: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTween {
    pub id: isize,
    pub from: Rect,
    pub to: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MotionPlan {
    tweens: Vec<FrameTween>,
    reduced: bool,
}

impl MotionPlan {
    pub fn new(tweens: Vec<FrameTween>, reduced: bool) -> Self {
        Self { tweens, reduced }
    }

    pub fn frames_at(&self, elapsed: Duration) -> Vec<(isize, Rect)> {
        let t = animation_progress(elapsed, TILE_DURATION, self.reduced);
        self.tweens
            .iter()
            .map(|tween| (tween.id, interpolate_frame(tween.from, tween.to, t)))
            .collect()
    }

    pub fn finished(&self, elapsed: Duration) -> bool {
        self.reduced || elapsed >= TILE_DURATION || self.tweens.is_empty()
    }

    pub fn targets(&self) -> Vec<(isize, Rect)> {
        self.tweens
            .iter()
            .map(|tween| (tween.id, tween.to))
            .collect()
    }
}

pub fn should_animate(reduced_motion: bool) -> bool {
    !reduced_motion
}

pub fn reduced_motion_from_system(client_area_animation: bool) -> bool {
    !client_area_animation
}

pub fn animation_progress(elapsed: Duration, duration: Duration, reduced: bool) -> f64 {
    if reduced || duration.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
}

/// Cubic ease-out: faster at the start, slower as the frame settles.
pub fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn interpolate_frame(from: Rect, to: Rect, t: f64) -> Rect {
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 {
        return to;
    }
    let e = ease_out(t);
    Rect::new(
        lerp(from.x, to.x, e),
        lerp(from.y, to.y, e),
        lerp(from.w, to.w, e).max(1),
        lerp(from.h, to.h, e).max(1),
    )
}

fn lerp(from: i32, to: i32, t: f64) -> i32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * t).round() as i32
}
