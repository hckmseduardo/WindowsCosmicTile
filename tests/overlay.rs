use cosmitile::core::Rect;
use cosmitile::overlay::{cluster_chrome, facing_bridge, OverlayMetrics};

fn metrics() -> OverlayMetrics {
    OverlayMetrics {
        rim: 6,
        proximity: 48,
        corner: 14,
    }
}

#[test]
fn shared_outline_contains_every_tiled_frame() {
    let frames = [
        Rect::new(8, 8, 940, 1064),
        Rect::new(958, 8, 954, 527),
        Rect::new(958, 545, 954, 527),
    ];
    let chrome = cluster_chrome(&frames, metrics()).expect("cluster");
    for frame in frames {
        assert!(chrome.outline.x <= frame.x);
        assert!(chrome.outline.y <= frame.y);
        assert!(chrome.outline.right() >= frame.right());
        assert!(chrome.outline.bottom() >= frame.bottom());
        assert!(chrome.outline.overlap(frame) == i64::from(frame.w) * i64::from(frame.h));
    }
    assert_eq!(chrome.corner, 14);
    assert_eq!(chrome.rims.len(), 3);
}

#[test]
fn nearby_side_by_side_windows_grow_a_bridge_in_the_gap() {
    let left = Rect::new(0, 40, 500, 800);
    let right = Rect::new(510, 40, 500, 800);
    let chrome = cluster_chrome(&[left, right], metrics()).expect("cluster");
    assert_eq!(chrome.bridges.len(), 1);
    let bridge = chrome.bridges[0];
    assert!(bridge.x >= left.right());
    assert!(bridge.right() <= right.x);
    assert!(bridge.y >= left.y);
    assert!(bridge.bottom() <= left.bottom());
    assert!(bridge.w > 0 && bridge.h > 0);
}

#[test]
fn stacked_windows_bridge_across_the_vertical_gap() {
    let top = Rect::new(100, 0, 600, 400);
    let bottom = Rect::new(100, 412, 600, 400);
    let bridge = facing_bridge(top, bottom, 48).expect("vertical bridge");
    assert!(bridge.y >= top.bottom());
    assert!(bridge.bottom() <= bottom.y);
    assert!(bridge.x >= top.x);
    assert!(bridge.right() <= top.right());
}

#[test]
fn distant_windows_do_not_grow_a_bridge() {
    let left = Rect::new(0, 0, 400, 400);
    let right = Rect::new(800, 0, 400, 400);
    assert!(facing_bridge(left, right, 48).is_none());
    let chrome = cluster_chrome(&[left, right], metrics()).expect("cluster");
    assert!(chrome.bridges.is_empty());
}

#[test]
fn flush_neighbors_still_count_as_close() {
    let left = Rect::new(0, 0, 500, 600);
    let right = Rect::new(500, 0, 500, 600);
    let bridge = facing_bridge(left, right, 48).expect("flush seam");
    assert!(bridge.h > 0);
    assert!(bridge.w >= 1);
    assert!(bridge.x < right.x + 1 && bridge.right() > left.right() - 1);
}

#[test]
fn bridges_follow_windows_as_they_approach() {
    let left = Rect::new(0, 0, 400, 500);
    let far = Rect::new(520, 0, 400, 500);
    let near = Rect::new(430, 0, 400, 500);
    assert!(facing_bridge(left, far, 48).is_none());
    assert!(facing_bridge(left, near, 48).is_some());
}

#[test]
fn negative_coordinates_keep_the_bridge_inside_the_gap() {
    let left = Rect::new(-1920, 30, 950, 1000);
    let right = Rect::new(-960, 30, 950, 1000);
    let chrome = cluster_chrome(&[left, right], metrics()).expect("cluster");
    assert_eq!(chrome.bridges.len(), 1);
    let bridge = chrome.bridges[0];
    assert!(bridge.x >= left.right());
    assert!(bridge.right() <= right.x);
    assert!(chrome.outline.x <= left.x);
    assert!(chrome.outline.right() >= right.right());
}

#[test]
fn overlapping_vertical_span_sets_bridge_height() {
    let left = Rect::new(0, 0, 400, 800);
    let right = Rect::new(410, 200, 400, 300);
    let bridge = facing_bridge(left, right, 48).expect("partial overlap");
    assert_eq!(bridge.y, 200);
    assert_eq!(bridge.bottom(), 500);
}

#[test]
fn an_empty_cluster_has_no_overlay() {
    assert!(cluster_chrome(&[], metrics()).is_none());
}
