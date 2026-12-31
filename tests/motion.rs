use cosmitile::core::Rect;
use cosmitile::motion::{
    animation_progress, ease_out, interpolate_frame, reduced_motion_from_system, should_animate,
    FrameTween, MotionPlan, TILE_DURATION,
};
use std::time::Duration;

#[test]
fn tile_duration_is_in_the_video_ease_window() {
    assert!(TILE_DURATION >= Duration::from_millis(600));
    assert!(TILE_DURATION <= Duration::from_millis(800));
}

#[test]
fn interpolation_starts_at_the_current_frame_and_ends_on_the_tile() {
    let from = Rect::new(40, 80, 420, 300);
    let to = Rect::new(10, 10, 950, 1060);
    assert_eq!(interpolate_frame(from, to, 0.0), from);
    assert_eq!(interpolate_frame(from, to, 1.0), to);
}

#[test]
fn ease_out_moves_farther_than_linear_halfway() {
    let from = Rect::new(0, 0, 200, 200);
    let to = Rect::new(400, 0, 200, 200);
    let mid = interpolate_frame(from, to, 0.5);
    assert!(mid.x > 200, "ease-out should already be past the midpoint");
    assert!(mid.x < 400);
    assert_eq!(mid.w, 200);
}

#[test]
fn ease_out_is_clamped_and_monotonic() {
    assert_eq!(ease_out(-1.0), 0.0);
    assert_eq!(ease_out(2.0), 1.0);
    let mut previous = 0.0;
    for step in 0..=10 {
        let value = ease_out(step as f64 / 10.0);
        assert!(value >= previous);
        previous = value;
    }
}

#[test]
fn reduced_motion_skips_the_tween() {
    assert!(!should_animate(true));
    assert!(should_animate(false));
    assert!(reduced_motion_from_system(false));
    assert!(!reduced_motion_from_system(true));
    assert_eq!(
        animation_progress(Duration::from_millis(20), TILE_DURATION, true),
        1.0
    );
    let from = Rect::new(80, 90, 300, 200);
    let to = Rect::new(0, 0, 800, 600);
    let plan = MotionPlan::new(vec![FrameTween { id: 7, from, to }], true);
    assert!(plan.finished(Duration::ZERO));
    assert_eq!(plan.frames_at(Duration::ZERO), vec![(7, to)]);
}

#[test]
fn animated_plan_follows_elapsed_time_toward_the_tile() {
    let from = Rect::new(100, 40, 360, 280);
    let to = Rect::new(8, 8, 900, 700);
    let plan = MotionPlan::new(vec![FrameTween { id: 3, from, to }], false);
    assert!(!plan.finished(Duration::ZERO));
    assert_eq!(plan.frames_at(Duration::ZERO), vec![(3, from)]);
    let mid = plan.frames_at(TILE_DURATION / 2)[0].1;
    assert_ne!(mid, from);
    assert_ne!(mid, to);
    assert!(mid.x < from.x && mid.x > to.x);
    assert!(plan.finished(TILE_DURATION));
    assert_eq!(plan.frames_at(TILE_DURATION), vec![(3, to)]);
}

#[test]
fn restore_tweens_travel_back_to_the_saved_frame() {
    let tiled = Rect::new(8, 8, 940, 500);
    let original = Rect::new(220, 140, 640, 420);
    let plan = MotionPlan::new(
        vec![FrameTween {
            id: 11,
            from: tiled,
            to: original,
        }],
        false,
    );
    let start = plan.frames_at(Duration::ZERO)[0].1;
    let end = plan.frames_at(TILE_DURATION)[0].1;
    assert_eq!(start, tiled);
    assert_eq!(end, original);
    let mid = plan.frames_at(TILE_DURATION / 2)[0].1;
    assert!(mid.x > tiled.x && mid.x < original.x);
}

#[test]
fn negative_monitor_coordinates_interpolate_without_flipping() {
    let from = Rect::new(-1800, 40, 400, 300);
    let to = Rect::new(-1910, 30, 940, 1040);
    let mid = interpolate_frame(from, to, 0.5);
    assert!(mid.x < from.x && mid.x > to.x);
    assert_eq!(interpolate_frame(from, to, 1.0), to);
}
