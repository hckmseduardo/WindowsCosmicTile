//! Session-local layout pages for one display.
use crate::core::{choose_target, Layout, Rect, Size};
use std::collections::BTreeMap;

const PAGE_SIZE: usize = 4;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Pages {
    trees: Vec<Layout>,
    active: usize,
}

impl Pages {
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
        let has_room = |tree: &Layout| tree.ids().len() < PAGE_SIZE;
        let index = self
            .current()
            .filter(|tree| has_room(tree))
            .map(|_| self.active)
            .or_else(|| self.trees.iter().position(has_room));
        if let Some(index) = index {
            let tree = &mut self.trees[index];
            let frames = tree.frames_with_minimums(work.inset(gap), gap, minimums);
            let target = choose_target(&frames, preferred, gap);
            let axis = target
                .and_then(|id| frames.get(&id))
                .copied()
                .unwrap_or(work)
                .split_axis();
            tree.insert(id, target, axis);
        } else {
            self.trees.push(Layout::Leaf(id));
        }
    }

    pub fn remove(&mut self, id: isize) {
        let Some(index) = self.page_of(id) else {
            return;
        };
        if let Some(tree) = self.trees[index].clone().remove(id) {
            self.trees[index] = tree;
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
        assert_eq!(
            pages.members().filter(|(_, visible)| *visible).count(),
            PAGE_SIZE
        );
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
