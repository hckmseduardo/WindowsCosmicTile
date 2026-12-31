//! Decorative cluster chrome geometry. This is drawn around rectangular HWNDs;
//! it does not reshape the foreign windows themselves.
use crate::core::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayMetrics {
    pub rim: i32,
    pub proximity: i32,
    pub corner: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClusterChrome {
    pub outline: Rect,
    pub rims: Vec<Rect>,
    pub bridges: Vec<Rect>,
    pub corner: i32,
}

impl OverlayMetrics {
    pub fn scaled(self, dpi: u32) -> Self {
        let scale = |value: i32| ((value * dpi.max(96) as i32) + 48) / 96;
        Self {
            rim: scale(self.rim).max(1),
            proximity: scale(self.proximity).max(1),
            corner: scale(self.corner).max(1),
        }
    }
}

pub const DEFAULT_METRICS: OverlayMetrics = OverlayMetrics {
    rim: 6,
    proximity: 48,
    corner: 14,
};

pub fn cluster_chrome(frames: &[Rect], metrics: OverlayMetrics) -> Option<ClusterChrome> {
    let frames: Vec<Rect> = frames
        .iter()
        .copied()
        .filter(|frame| frame.w > 0 && frame.h > 0)
        .collect();
    if frames.is_empty() {
        return None;
    }
    let rim = metrics.rim.max(0);
    let outline = inflate(union(&frames), rim);
    let rims = frames.iter().map(|frame| inflate(*frame, rim)).collect();
    let mut bridges = Vec::new();
    for (index, first) in frames.iter().enumerate() {
        for second in frames.iter().skip(index + 1) {
            if let Some(bridge) = facing_bridge(*first, *second, metrics.proximity) {
                bridges.push(bridge);
            }
        }
    }
    Some(ClusterChrome {
        outline,
        rims,
        bridges,
        corner: metrics.corner.max(1),
    })
}

/// Bridge across the gap between two facing edges while they are close.
pub fn facing_bridge(a: Rect, b: Rect, proximity: i32) -> Option<Rect> {
    let proximity = proximity.max(0);
    horizontal_bridge(a, b, proximity)
        .or_else(|| horizontal_bridge(b, a, proximity))
        .or_else(|| vertical_bridge(a, b, proximity))
        .or_else(|| vertical_bridge(b, a, proximity))
}

fn horizontal_bridge(left: Rect, right: Rect, proximity: i32) -> Option<Rect> {
    if left.right() > right.x {
        return None;
    }
    let gap = right.x - left.right();
    if gap > proximity {
        return None;
    }
    let top = left.y.max(right.y);
    let bottom = left.bottom().min(right.bottom());
    if bottom <= top {
        return None;
    }
    // Keep a visible seam when the windows are flush.
    let width = gap.max(1);
    let x = if gap == 0 {
        left.right() - width / 2
    } else {
        left.right()
    };
    Some(Rect::new(x, top, width, bottom - top))
}

fn vertical_bridge(top: Rect, bottom: Rect, proximity: i32) -> Option<Rect> {
    if top.bottom() > bottom.y {
        return None;
    }
    let gap = bottom.y - top.bottom();
    if gap > proximity {
        return None;
    }
    let left = top.x.max(bottom.x);
    let right = top.right().min(bottom.right());
    if right <= left {
        return None;
    }
    let height = gap.max(1);
    let y = if gap == 0 {
        top.bottom() - height / 2
    } else {
        top.bottom()
    };
    Some(Rect::new(left, y, right - left, height))
}

fn union(frames: &[Rect]) -> Rect {
    let x = frames.iter().map(|frame| frame.x).min().unwrap_or(0);
    let y = frames.iter().map(|frame| frame.y).min().unwrap_or(0);
    let right = frames.iter().map(|frame| frame.right()).max().unwrap_or(0);
    let bottom = frames.iter().map(|frame| frame.bottom()).max().unwrap_or(0);
    Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
}

fn inflate(frame: Rect, rim: i32) -> Rect {
    Rect::new(
        frame.x - rim,
        frame.y - rim,
        frame.w + 2 * rim,
        frame.h + 2 * rim,
    )
}
