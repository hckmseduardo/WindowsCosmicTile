//! Platform-independent layout geometry. All coordinates are desktop pixels.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}
impl Axis {
    fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}
impl Size {
    fn split(self, other: Self, axis: Axis, gap: i32) -> Self {
        match axis {
            Axis::Horizontal => Self {
                w: self.w.saturating_add(other.w).saturating_add(gap),
                h: self.h.max(other.h),
            },
            Axis::Vertical => Self {
                w: self.w.max(other.w),
                h: self.h.saturating_add(other.h).saturating_add(gap),
            },
        }
    }
    fn fits(self, rect: Rect) -> bool {
        self.w <= rect.w && self.h <= rect.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }
    pub fn inset(self, gap: i32) -> Self {
        let gap = gap.max(0).min(self.w.min(self.h).max(0) / 2);
        Self::new(
            self.x + gap,
            self.y + gap,
            (self.w - 2 * gap).max(0),
            (self.h - 2 * gap).max(0),
        )
    }
    pub fn clamped(self, bounds: Self) -> Self {
        let w = self.w.max(1).min(bounds.w.max(1));
        let h = self.h.max(1).min(bounds.h.max(1));
        Self::new(
            self.x.max(bounds.x).min(bounds.right() - w),
            self.y.max(bounds.y).min(bounds.bottom() - h),
            w,
            h,
        )
    }
    pub fn overlap(self, other: Self) -> i64 {
        i64::from((self.right().min(other.right()) - self.x.max(other.x)).max(0))
            * i64::from((self.bottom().min(other.bottom()) - self.y.max(other.y)).max(0))
    }
    pub fn split_axis(self) -> Axis {
        if self.w >= self.h {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }
    pub fn matches_placement(self, actual: Self) -> bool {
        // DPI and DWM border conversions can round either edge by a pixel.
        self.matches_origin(actual)
            && self.right().abs_diff(actual.right()) <= 1
            && self.bottom().abs_diff(actual.bottom()) <= 1
    }
    pub fn matches_origin(self, actual: Self) -> bool {
        self.x.abs_diff(actual.x) <= 1 && self.y.abs_diff(actual.y) <= 1
    }
    pub fn observed_minimum(self, first: Self, corrected: Self) -> Size {
        // The corrective move must have reached the tile so an entirely
        // ignored placement cannot turn the window's current size into a minimum.
        if !self.matches_origin(corrected) {
            return Size::default();
        }
        let stable_minimum = |wanted: i32, first: i32, corrected: i32| {
            if corrected > wanted.saturating_add(2) && first.abs_diff(corrected) <= 1 {
                corrected
            } else {
                0
            }
        };
        Size {
            w: stable_minimum(self.w, first.w, corrected.w),
            h: stable_minimum(self.h, first.h, corrected.h),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitRatio {
    Fraction(f64),
    FirstOfBands(u8),
}

impl SplitRatio {
    fn fraction(self) -> f64 {
        match self {
            Self::Fraction(value) => value,
            Self::FirstOfBands(count) => 1.0 / f64::from(count.max(1)),
        }
    }

    fn first_length(self, available: i32, gap: i32) -> i32 {
        // The current divider has already been deducted. Equal bands also
        // share the space occupied by dividers farther along the same axis.
        let inner_gaps = match self {
            Self::FirstOfBands(count) => i32::from(count.saturating_sub(2)),
            Self::Fraction(_) => 0,
        };
        let space = (available - gap.saturating_mul(inner_gaps)).max(0);
        (f64::from(space) * self.fraction()).round() as i32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    Leaf(isize),
    Split(Axis, SplitRatio, Box<Layout>, Box<Layout>),
}
impl Layout {
    pub fn split(axis: Axis, ratio: f64, first: Self, second: Self) -> Self {
        Self::branch(
            axis,
            SplitRatio::Fraction(ratio.clamp(0.15, 0.85)),
            first,
            second,
        )
    }
    pub(crate) fn first_of_bands(axis: Axis, count: u8, first: Self, rest: Self) -> Self {
        Self::branch(axis, SplitRatio::FirstOfBands(count), first, rest)
    }
    fn branch(axis: Axis, ratio: SplitRatio, first: Self, second: Self) -> Self {
        Self::Split(axis, ratio, Box::new(first), Box::new(second))
    }
    pub fn ids(&self) -> Vec<isize> {
        match self {
            Self::Leaf(id) => vec![*id],
            Self::Split(_, _, a, b) => [a.ids(), b.ids()].concat(),
        }
    }
    pub fn contains(&self, id: isize) -> bool {
        match self {
            Self::Leaf(value) => *value == id,
            Self::Split(_, _, a, b) => a.contains(id) || b.contains(id),
        }
    }
    pub fn frames(&self, rect: Rect, gap: i32) -> BTreeMap<isize, Rect> {
        self.frames_with_minimums(rect, gap, &BTreeMap::new())
    }
    pub fn frames_with_minimums(
        &self,
        rect: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
    ) -> BTreeMap<isize, Rect> {
        let mut frames = BTreeMap::new();
        self.place(rect, gap.max(0), minimums, &mut frames);
        frames
    }
    /// Look for a layout that fits observed minimums while keeping every window tiled.
    pub fn regroup_for_minimums(
        &self,
        rect: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
    ) -> Option<Self> {
        if minimums.is_empty() {
            return None;
        }
        let Self::Split(axis, ratio, a, b) = self else {
            return None;
        };
        let ids = self.ids();
        if ids.len() < 3 {
            return None;
        }
        let fits = |id, frame: Rect| {
            frame.w > 0 && frame.h > 0 && minimums.get(&id).is_none_or(|size| size.fits(frame))
        };
        let frames = self.frames_with_minimums(rect, gap, minimums);
        if frames.iter().all(|(id, frame)| fits(*id, *frame)) {
            return None;
        }
        let all_fit = |layout: &Self| {
            layout
                .frames_with_minimums(rect, gap, minimums)
                .into_iter()
                .all(|(id, frame)| fits(id, frame))
        };

        // Try reusing an existing full row or column before changing splits.
        let single = match (&**a, &**b) {
            (Self::Leaf(id), _) | (_, Self::Leaf(id)) => Some(*id),
            _ => None,
        };
        if let Some(single) = single {
            if let Some(fitted) = ids
                .iter()
                .copied()
                .filter(|id| *id != single)
                .map(|id| self.swapped(single, id))
                .find(all_fit)
            {
                return Some(fitted);
            }
        }

        let mut constrained: Vec<_> = ids
            .into_iter()
            .filter_map(|id| minimums.get(&id).map(|size| (id, size)))
            .collect();
        constrained.sort_by_key(|(_, size)| {
            std::cmp::Reverse(
                (i64::from(size.w) * i64::from(rect.h)).max(i64::from(size.h) * i64::from(rect.w)),
            )
        });
        for (id, _) in constrained {
            let Some(remaining) = self.clone().remove(id) else {
                continue;
            };
            let frame = frames[&id];
            for axis in [*axis, axis.other()] {
                // Give the constrained window its own span on the nearer edge.
                let place_first = match axis {
                    Axis::Horizontal => frame.x - rect.x <= rect.right() - frame.right(),
                    Axis::Vertical => frame.y - rect.y <= rect.bottom() - frame.bottom(),
                };
                // Try the existing group, then stack its tiles if it needs
                // the full width or height of the neighboring span.
                for group in [remaining.clone(), remaining.aligned(axis.other())] {
                    let leaf = Self::Leaf(id);
                    let (a, b) = if place_first {
                        (leaf, group)
                    } else {
                        (group, leaf)
                    };
                    let candidate = Self::branch(axis, *ratio, a, b);
                    if all_fit(&candidate) {
                        return Some(candidate);
                    }
                }
            }
        }
        None
    }
    fn aligned(&self, axis: Axis) -> Self {
        match self {
            Self::Leaf(id) => Self::Leaf(*id),
            Self::Split(_, ratio, a, b) => {
                Self::branch(axis, *ratio, a.aligned(axis), b.aligned(axis))
            }
        }
    }
    fn minimum_size(&self, gap: i32, minimums: &BTreeMap<isize, Size>) -> Size {
        match self {
            Self::Leaf(id) => {
                let observed = minimums.get(id).copied().unwrap_or_default();
                Size {
                    w: observed.w.max(1),
                    h: observed.h.max(1),
                }
            }
            Self::Split(axis, _, a, b) => {
                a.minimum_size(gap, minimums)
                    .split(b.minimum_size(gap, minimums), *axis, gap)
            }
        }
    }
    fn place(
        &self,
        rect: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
        frames: &mut BTreeMap<isize, Rect>,
    ) {
        match self {
            Self::Leaf(id) => {
                frames.insert(*id, rect);
            }
            Self::Split(axis, ratio, a, b) => {
                let (mut axis, mut minimum_a, mut minimum_b) =
                    (*axis, Size::default(), Size::default());
                if !minimums.is_empty() {
                    minimum_a = a.minimum_size(gap, minimums);
                    minimum_b = b.minimum_size(gap, minimums);
                    let alternate = axis.other();
                    if !minimum_a.split(minimum_b, axis, gap).fits(rect)
                        && minimum_a.split(minimum_b, alternate, gap).fits(rect)
                    {
                        axis = alternate;
                    }
                }
                let (length, lower, other_minimum) = match axis {
                    Axis::Horizontal => (rect.w, minimum_a.w, minimum_b.w),
                    Axis::Vertical => (rect.h, minimum_a.h, minimum_b.h),
                };
                let gap = gap.min(length.max(0));
                let available = length.max(0) - gap;
                let mut first = ratio.first_length(available, gap);
                let upper = available - other_minimum;
                if lower <= upper {
                    first = first.clamp(lower, upper);
                }
                let mut ra = rect;
                let mut rb = rect;
                match axis {
                    Axis::Horizontal => {
                        ra.w = first;
                        rb.x += first + gap;
                        rb.w = available - first;
                    }
                    Axis::Vertical => {
                        ra.h = first;
                        rb.y += first + gap;
                        rb.h = available - first;
                    }
                }
                a.place(ra, gap, minimums, frames);
                b.place(rb, gap, minimums, frames);
            }
        }
    }
    pub fn insert(&mut self, id: isize, target: Option<isize>, axis: Axis) {
        if self.contains(id) {
            return;
        }
        let anchor = target
            .filter(|id| self.contains(*id))
            .unwrap_or_else(|| *self.ids().last().unwrap());
        self.insert_known(id, anchor, axis);
    }
    fn insert_known(&mut self, id: isize, target: isize, axis: Axis) {
        match self {
            Self::Leaf(value) if *value == target => {
                *self = Self::split(axis, 0.5, self.clone(), Self::Leaf(id))
            }
            Self::Leaf(_) => (),
            Self::Split(_, _, a, b) => {
                if b.contains(target) {
                    b.insert_known(id, target, axis);
                } else {
                    a.insert_known(id, target, axis);
                }
            }
        }
    }
    pub fn remove(self, id: isize) -> Option<Self> {
        match self {
            Self::Leaf(value) => {
                if value == id {
                    None
                } else {
                    Some(self)
                }
            }
            Self::Split(axis, ratio, a, b) => match (a.remove(id), b.remove(id)) {
                (Some(a), Some(b)) => Some(Self::branch(axis, ratio, a, b)),
                (a, b) => a.or(b),
            },
        }
    }
    pub fn swapped(&self, first: isize, second: isize) -> Self {
        match self {
            Self::Leaf(id) => Self::Leaf(if *id == first {
                second
            } else if *id == second {
                first
            } else {
                *id
            }),
            Self::Split(axis, ratio, a, b) => Self::branch(
                *axis,
                *ratio,
                a.swapped(first, second),
                b.swapped(first, second),
            ),
        }
    }
    fn has_axis(&self, id: isize, requested: Axis) -> bool {
        match self {
            Self::Leaf(_) => false,
            Self::Split(axis, _, a, b) => {
                self.contains(id)
                    && (*axis == requested
                        || a.has_axis(id, requested)
                        || b.has_axis(id, requested))
            }
        }
    }
    pub fn resized(&self, id: isize, requested: Axis, delta: f64) -> Self {
        match self {
            Self::Leaf(_) => self.clone(),
            Self::Split(axis, ratio, a, b) if self.contains(id) => {
                if a.contains(id) {
                    if a.has_axis(id, requested) {
                        return Self::branch(
                            *axis,
                            *ratio,
                            a.resized(id, requested, delta),
                            *b.clone(),
                        );
                    }
                    if *axis == requested {
                        return Self::split(
                            *axis,
                            ratio.fraction() + delta,
                            *a.clone(),
                            *b.clone(),
                        );
                    }
                } else {
                    if b.has_axis(id, requested) {
                        return Self::branch(
                            *axis,
                            *ratio,
                            *a.clone(),
                            b.resized(id, requested, delta),
                        );
                    }
                    if *axis == requested {
                        return Self::split(
                            *axis,
                            ratio.fraction() - delta,
                            *a.clone(),
                            *b.clone(),
                        );
                    }
                }
                self.clone()
            }
            _ => self.clone(),
        }
    }
    pub fn rotated(&self, id: isize) -> Self {
        match self {
            Self::Split(axis, ratio, a, b) => {
                if matches!(**a, Self::Leaf(value) if value == id)
                    || matches!(**b, Self::Leaf(value) if value == id)
                {
                    return Self::branch(
                        if *axis == Axis::Horizontal {
                            Axis::Vertical
                        } else {
                            Axis::Horizontal
                        },
                        *ratio,
                        *a.clone(),
                        *b.clone(),
                    );
                }
                Self::branch(*axis, *ratio, a.rotated(id), b.rotated(id))
            }
            _ => self.clone(),
        }
    }
}

#[derive(Default)]
pub struct MonitorState {
    pub active: BTreeSet<String>,
}
impl MonitorState {
    pub fn enabled(&self, id: &str) -> bool {
        self.active.contains(id)
    }
    pub fn toggle(&mut self, id: String) {
        if !self.active.insert(id.clone()) {
            self.active.remove(&id);
        }
    }
    pub fn retain_connected(&mut self, connected: &[String]) {
        self.active.retain(|id| connected.contains(id));
    }
    pub fn toggle_all(&mut self, connected: &[String]) {
        if connected.iter().all(|id| self.enabled(id)) {
            self.active.clear();
        } else {
            self.active = connected.iter().cloned().collect();
        }
    }
}

pub fn choose_target(
    frames: &BTreeMap<isize, Rect>,
    preferred: Option<isize>,
    gap: i32,
) -> Option<isize> {
    let fits =
        |r: Rect| ((r.w - gap) / 2 >= 480 && r.h >= 300) || ((r.h - gap) / 2 >= 300 && r.w >= 480);
    if let Some(id) = preferred {
        if frames.get(&id).is_some_and(|r| fits(*r)) {
            return Some(id);
        }
    }
    frames
        .iter()
        .max_by_key(|(id, r)| {
            (
                fits(**r),
                i64::from(r.w) * i64::from(r.h),
                std::cmp::Reverse(**id),
            )
        })
        .map(|(id, _)| *id)
}
pub fn neighbor(frames: &BTreeMap<isize, Rect>, current: isize, dx: i32, dy: i32) -> Option<isize> {
    neighbor_from(
        *frames.get(&current)?,
        frames
            .iter()
            .filter(|(id, _)| **id != current)
            .map(|(id, frame)| (*id, *frame)),
        dx,
        dy,
    )
}

pub fn neighbor_from(
    origin: Rect,
    candidates: impl IntoIterator<Item = (isize, Rect)>,
    dx: i32,
    dy: i32,
) -> Option<isize> {
    candidates
        .into_iter()
        .filter_map(|(id, r)| {
            let x =
                (i64::from(r.x) - i64::from(origin.x)) * 2 + i64::from(r.w) - i64::from(origin.w);
            let y =
                (i64::from(r.y) - i64::from(origin.y)) * 2 + i64::from(r.h) - i64::from(origin.h);
            let forward = x * i64::from(dx) + y * i64::from(dy);
            if forward <= 0 {
                return None;
            }
            Some((
                id,
                forward + 3 * (x * i64::from(dy) - y * i64::from(dx)).abs(),
            ))
        })
        .min_by_key(|(id, score)| (*score, *id))
        .map(|(id, _)| id)
}

/// Exclude structural dialog/utility types; no localized title matching.
pub fn window_eligible(child: bool, resizable: bool, auxiliary: bool, class_name: &str) -> bool {
    !child
        && resizable
        && !auxiliary
        && class_name != "#32770"
        && class_name != "tooltips_class32"
        && class_name != "Progman"
        && class_name != "WorkerW"
        && class_name != "Shell_TrayWnd"
}

/// A queued Win32 move must be observed before the window rejoins a layout.
#[derive(Default)]
pub struct Transfers {
    pending: BTreeMap<isize, (String, std::time::Instant)>,
}
impl Transfers {
    pub fn request(&mut self, id: isize, destination: String, now: std::time::Instant) {
        self.pending
            .insert(id, (destination, now + std::time::Duration::from_secs(2)));
    }
    pub fn defer(&mut self, id: isize, actual: &str, now: std::time::Instant) -> bool {
        let waiting = self
            .pending
            .get(&id)
            .is_some_and(|(destination, deadline)| destination != actual && now < *deadline);
        if !waiting {
            self.pending.remove(&id);
        }
        waiting
    }
    pub fn expire(&mut self, now: std::time::Instant) {
        self.pending.retain(|_, (_, deadline)| now < *deadline);
    }
}
