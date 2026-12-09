//! Session-local layout pages for one display.
use crate::core::{choose_target, Axis, Layout, Rect, Size};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PageLayout {
    #[default]
    Automatic,
    TwoColumns,
    MainAndStack,
    Grid,
}

impl PageLayout {
    fn capacity(self) -> usize {
        match self {
            Self::TwoColumns => 2,
            Self::MainAndStack => 3,
            Self::Automatic | Self::Grid => 4,
        }
    }
}

// Leaf order matches the spatial order of the tree (left column first).
fn preset_tree(ids: &[isize]) -> Layout {
    use Axis::{Horizontal, Vertical};
    use Layout::Leaf;
    let pair = |axis, first, second| Layout::split(axis, 0.5, first, second);
    match *ids {
        [a] => Leaf(a),
        [a, b] => pair(Horizontal, Leaf(a), Leaf(b)),
        [a, b, c] => pair(Horizontal, Leaf(a), pair(Vertical, Leaf(b), Leaf(c))),
        [a, b, c, d] => pair(
            Horizontal,
            pair(Vertical, Leaf(a), Leaf(b)),
            pair(Vertical, Leaf(c), Leaf(d)),
        ),
        _ => unreachable!("a populated page has one to four tiles"),
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Pages {
    trees: Vec<Layout>,
    active: usize,
    layout: PageLayout,
}

impl Pages {
    pub fn new(layout: PageLayout) -> Self {
        Self {
            layout,
            ..Self::default()
        }
    }

    pub fn set_layout(
        &mut self,
        layout: PageLayout,
        focused: Option<isize>,
        work: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
    ) {
        if self.layout == layout {
            return;
        }
        let anchor = focused
            .filter(|id| self.contains(*id))
            .or_else(|| self.current()?.ids().first().copied());
        let ids: Vec<_> = self.trees.iter().flat_map(Layout::ids).collect();
        *self = Self::new(layout);
        for group in ids.chunks(layout.capacity()) {
            if layout == PageLayout::Automatic {
                let mut tree = Layout::Leaf(group[0]);
                for &id in &group[1..] {
                    Self::insert_automatic(&mut tree, id, None, work, gap, minimums);
                }
                self.trees.push(tree);
            } else {
                self.trees.push(preset_tree(group));
            }
        }
        if let Some(anchor) = anchor {
            self.select_window(anchor);
        }
    }

    pub fn position(&self) -> (usize, usize) {
        (self.active, self.trees.len())
    }

    pub fn current(&self) -> Option<&Layout> {
        self.trees.get(self.active)
    }

    pub fn current_mut(&mut self) -> Option<&mut Layout> {
        self.trees.get_mut(self.active)
    }

    pub fn members(&self) -> impl Iterator<Item = (isize, bool)> + '_ {
        self.trees
            .iter()
            .enumerate()
            .flat_map(move |(index, tree)| {
                tree.ids()
                    .into_iter()
                    .map(move |id| (id, index == self.active))
            })
    }

    fn page_of(&self, id: isize) -> Option<usize> {
        self.trees.iter().position(|tree| tree.contains(id))
    }

    pub fn contains(&self, id: isize) -> bool {
        self.page_of(id).is_some()
    }

    pub fn insert(
        &mut self,
        id: isize,
        preferred: Option<isize>,
        work: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
    ) {
        if self.contains(id) {
            return;
        }
        // Keep existing groups intact and use room on the visible page first.
        let has_room = |tree: &Layout| tree.ids().len() < self.layout.capacity();
        let index = self
            .current()
            .filter(|tree| has_room(tree))
            .map(|_| self.active)
            .or_else(|| self.trees.iter().position(has_room));
        if let Some(index) = index {
            let tree = &mut self.trees[index];
            if self.layout == PageLayout::Automatic {
                Self::insert_automatic(tree, id, preferred, work, gap, minimums);
            } else {
                let mut ids = tree.ids();
                // Split the full-height left tile when filling a four-window
                // grid. Its two right-hand neighbors keep their places.
                if ids.len() == 3 {
                    ids.insert(1, id);
                } else {
                    ids.push(id);
                }
                *tree = preset_tree(&ids);
            }
        } else {
            self.trees.push(Layout::Leaf(id));
        }
    }

    fn insert_automatic(
        tree: &mut Layout,
        id: isize,
        preferred: Option<isize>,
        work: Rect,
        gap: i32,
        minimums: &BTreeMap<isize, Size>,
    ) {
        let frames = tree.frames_with_minimums(work.inset(gap), gap, minimums);
        let target = choose_target(&frames, preferred, gap);
        let axis = target
            .and_then(|id| frames.get(&id))
            .copied()
            .unwrap_or(work)
            .split_axis();
        tree.insert(id, target, axis);
    }

    pub fn remove(&mut self, id: isize) {
        let Some(index) = self.page_of(id) else {
            return;
        };
        if let Some(tree) = self.trees[index].clone().remove(id) {
            self.trees[index] = if self.layout == PageLayout::Automatic {
                tree
            } else {
                preset_tree(&tree.ids())
            };
        } else {
            self.trees.remove(index);
            if self.active > index || self.active == self.trees.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    pub fn select_window(&mut self, id: isize) {
        if let Some(index) = self.page_of(id) {
            self.active = index;
        }
    }

    pub fn turn(&mut self, forward: bool) -> Option<isize> {
        let count = self.trees.len();
        if count < 2 {
            return None;
        }
        self.active = (self.active + if forward { 1 } else { count - 1 }) % count;
        let ids = self.trees[self.active].ids();
        if forward { ids.first() } else { ids.last() }.copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages_with(count: isize) -> Pages {
        let mut pages = Pages::default();
        for id in 1..=count {
            pages.insert(id, None, Rect::new(0, 0, 1600, 900), 10, &BTreeMap::new());
        }
        pages
    }

    #[test]
    fn nine_windows_form_three_stable_pages_and_wrap_both_ways() {
        let mut pages = pages_with(9);
        assert_eq!(pages.position(), (0, 3));
        let first = pages.current().unwrap().clone();
        assert_eq!(first.ids().len(), 4);
        assert!((1..=4).all(|id| first.contains(id)));
        assert_eq!(pages.turn(false), Some(9));
        assert_eq!(pages.turn(true), first.ids().first().copied());
        pages.select_window(6);
        assert_eq!(pages.position(), (1, 3));
        assert!((5..=8).all(|id| pages.current().unwrap().contains(id)));
        assert_eq!(pages.turn(true), Some(9));
        pages.turn(true);
        assert_eq!(pages.current(), Some(&first));
    }

    #[test]
    fn presets_repage_all_windows_and_keep_the_selected_window_visible() {
        let mut pages = pages_with(9);
        let area = Rect::new(-1600, 20, 1600, 900);
        pages.select_window(8);
        let original_order: Vec<_> = pages.members().map(|(id, _)| id).collect();
        for (layout, capacity) in [
            (PageLayout::TwoColumns, 2),
            (PageLayout::MainAndStack, 3),
            (PageLayout::Grid, 4),
        ] {
            pages.set_layout(layout, Some(8), area, 8, &BTreeMap::new());
            assert_eq!(
                pages.trees.iter().map(Layout::ids).collect::<Vec<_>>(),
                original_order.chunks(capacity).collect::<Vec<_>>()
            );
            assert!(pages.current().unwrap().contains(8));
            let active = pages.position();
            pages.turn(true);
            pages.turn(false);
            assert_eq!(pages.position(), active);
        }
        pages.set_layout(PageLayout::Automatic, None, area, 8, &BTreeMap::new());
        assert_eq!(pages.position(), (1, 3));
        assert!(pages.current().unwrap().contains(8));
    }

    #[test]
    fn preset_shapes_fill_the_page_and_swaps_preserve_geometry() {
        let area = Rect::new(-1000, 26, 1000, 800);
        let left = Rect::new(-1000, 26, 500, 800);
        let right = Rect::new(-500, 26, 500, 800);
        let quarter = |x, y| Rect::new(x, y, 500, 400);
        for (layout, expected) in [
            (PageLayout::TwoColumns, vec![left, right]),
            (
                PageLayout::MainAndStack,
                vec![left, quarter(-500, 26), quarter(-500, 426)],
            ),
            (
                PageLayout::Grid,
                vec![
                    quarter(-1000, 26),
                    quarter(-500, 26),
                    quarter(-500, 426),
                    quarter(-1000, 426),
                ],
            ),
        ] {
            let mut pages = Pages::new(layout);
            let last = expected.len() as isize;
            for id in 1..=last + 1 {
                pages.insert(id, None, area, 0, &BTreeMap::new());
            }
            let tree = pages.current_mut().unwrap();
            let frames = tree.frames(area, 0);
            assert_eq!(frames.values().copied().collect::<Vec<_>>(), expected);
            *tree = tree.swapped(1, last);
            assert_eq!(tree.frames(area, 0)[&1], frames[&last]);
            assert_eq!(pages.turn(true), Some(last + 1));
            assert_eq!(pages.current().unwrap().frames(area, 0)[&(last + 1)], area);
            pages.remove(last + 1);
            assert_eq!(pages.current().unwrap().frames(area, 0)[&1], frames[&last]);
        }
    }

    #[test]
    fn adding_a_fourth_tile_preserves_the_right_column_and_removal_refills_the_space() {
        let mut pages = Pages::new(PageLayout::Grid);
        let area = Rect::new(0, 0, 1200, 800);
        for id in 1..=3 {
            pages.insert(id, None, area, 8, &BTreeMap::new());
        }
        let initial = pages.current().unwrap().frames(area, 8);
        pages.insert(4, None, area, 8, &BTreeMap::new());
        let full = pages.current().unwrap().frames(area, 8);
        assert_eq!(initial[&2], full[&2]);
        assert_eq!(initial[&3], full[&3]);
        pages.remove(4);
        assert_eq!(pages.current().unwrap().frames(area, 8), initial);
        pages.remove(1);
        let pair = pages.current().unwrap().frames(area, 8);
        assert_eq!(pair[&2].h, area.h);
        assert_eq!(pair[&3].h, area.h);
        assert!(pair[&2].right() < pair[&3].x);
    }

    #[test]
    fn an_edited_page_keeps_its_layout_when_other_pages_change() {
        let mut pages = pages_with(9);
        let tree = pages.current_mut().unwrap();
        *tree = tree.swapped(1, 3).rotated(2);
        let edited = tree.clone();
        pages.select_window(8);
        pages.remove(6);
        for id in [10, 10] {
            pages.insert(
                id,
                Some(7),
                Rect::new(0, 0, 1600, 900),
                10,
                &BTreeMap::new(),
            );
        }
        assert_eq!(pages.members().filter(|(_, visible)| *visible).count(), 4);
        assert!(pages.current().unwrap().contains(10));
        pages.select_window(1);
        assert_eq!(pages.current(), Some(&edited));
        assert_eq!(pages.members().count(), 9);
    }

    #[test]
    fn removing_tiles_preserves_groups_and_removing_an_empty_page_preserves_focus() {
        let mut pages = pages_with(9);
        pages.select_window(7);
        for id in 1..=4 {
            pages.remove(id);
        }
        assert_eq!(pages.position(), (0, 2));
        assert!(pages.current().unwrap().contains(7));
        pages.select_window(9);
        pages.remove(9);
        assert_eq!(pages.position(), (0, 1));
        assert!(pages.turn(false).is_none());
        for id in 5..=8 {
            pages.remove(id);
        }
        assert_eq!(pages.position(), (0, 0));
        assert!(pages.turn(true).is_none());
    }
}
