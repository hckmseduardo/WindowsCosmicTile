//! Preset geometry is shared by page placement and the tray thumbnails.
use crate::core::{Axis, Layout};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
enum Shape {
    Slot(usize),
    Columns(&'static [Shape]),
    Rows(&'static [Shape]),
    Weighted(Axis, f64, &'static [Shape; 2]),
}

use Axis::{Horizontal, Vertical};
use Shape::{Columns, Rows, Slot, Weighted};

// Slots fill in alphabetical order as windows arrive.
const A: Shape = Slot(0);
const B: Shape = Slot(1);
const C: Shape = Slot(2);
const D: Shape = Slot(3);

impl Shape {
    fn build(self, window: &mut impl FnMut(usize) -> Option<isize>) -> Option<Layout> {
        match self {
            Slot(slot) => window(slot).map(Layout::Leaf),
            Columns(shapes) => Self::equal_bands(Horizontal, shapes, window),
            Rows(shapes) => Self::equal_bands(Vertical, shapes, window),
            Weighted(axis, ratio, pair) => match (pair[0].build(window), pair[1].build(window)) {
                (Some(a), Some(b)) => Some(Layout::split(axis, ratio, a, b)),
                (a, b) => a.or(b),
            },
        }
    }

    fn equal_bands(
        axis: Axis,
        shapes: &[Shape],
        window: &mut impl FnMut(usize) -> Option<isize>,
    ) -> Option<Layout> {
        // Build in spatial order so partial pages and swapped tiles keep their order.
        let mut bands: Vec<_> = shapes.iter().filter_map(|s| s.build(window)).collect();
        let mut result = bands.pop()?;
        let mut count = 1;
        while let Some(first) = bands.pop() {
            count += 1;
            result = Layout::first_of_bands(axis, count, first, result);
        }
        Some(result)
    }
}

pub struct PresetGroup {
    pub capacity: usize,
    pub submenu: Option<&'static str>,
    pub layouts: &'static [PageLayout],
}

// Keep the persisted name, menu entry, page capacity and geometry together.
macro_rules! layouts {
    ($(($count:literal, $submenu:expr) { $($name:ident => $label:literal, $shape:expr;)+ })+) => {
        #[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
        #[serde(rename_all = "snake_case")]
        pub enum PageLayout {
            #[default]
            Automatic,
            $($($name,)+)+
        }

        const CATALOG: &[PageLayout] = &[PageLayout::Automatic, $($(PageLayout::$name,)+)+];

        pub const GROUPS: &[PresetGroup] = &[
            $(PresetGroup {
                capacity: $count,
                submenu: $submenu,
                layouts: &[$(PageLayout::$name,)+],
            },)+
        ];

        impl PageLayout {
            fn definition(self) -> (usize, &'static str, Option<Shape>) {
                match self {
                    Self::Automatic => (4, "Automatic (up to 4 windows)", None),
                    $($(Self::$name => ($count, $label, Some($shape)),)+)+
                }
            }
        }
    };
}

const THIRD: f64 = 1.0 / 3.0;
const TWO_THIRDS: f64 = 2.0 / 3.0;

layouts! {
    (2, None) {
        TwoColumns => "Equal columns", Columns(&[A, B]);
        TwoRows => "Equal rows", Rows(&[A, B]);
        WideLeft => "Wider on the left", Weighted(Horizontal, TWO_THIRDS, &[A, B]);
        WideRight => "Wider on the right", Weighted(Horizontal, THIRD, &[A, B]);
        TallTop => "Taller at the top", Weighted(Vertical, TWO_THIRDS, &[A, B]);
        TallBottom => "Taller at the bottom", Weighted(Vertical, THIRD, &[A, B]);
    }
    (3, None) {
        ThreeColumns => "Equal columns", Columns(&[A, B, C]);
        ThreeRows => "Equal rows", Rows(&[A, B, C]);
        MainAndStack => "Main pane on the left", Columns(&[A, Rows(&[B, C])]);
        MainRight => "Main pane on the right", Columns(&[Rows(&[B, C]), A]);
        MainTop => "Main pane at the top", Rows(&[A, Columns(&[B, C])]);
        MainBottom => "Main pane at the bottom", Rows(&[Columns(&[B, C]), A]);
    }
    (4, None) {
        Grid => "2 × 2 grid", Columns(&[Rows(&[A, D]), Rows(&[B, C])]);
        FourColumns => "Equal columns", Columns(&[A, B, C, D]);
        FourRows => "Equal rows", Rows(&[A, B, C, D]);
    }
    (4, Some("Main pane and three tiles")) {
        LeftWithThree => "Main pane on the left", Columns(&[A, Rows(&[B, C, D])]);
        RightWithThree => "Main pane on the right", Columns(&[Rows(&[B, C, D]), A]);
        TopWithThree => "Main pane at the top", Rows(&[A, Columns(&[B, C, D])]);
        BottomWithThree => "Main pane at the bottom", Rows(&[Columns(&[B, C, D]), A]);
    }
    (4, Some("Three bands with one divided")) {
        SplitLeftColumn => "Split left column", Columns(&[Rows(&[A, D]), B, C]);
        SplitMiddleColumn => "Split middle column", Columns(&[A, Rows(&[B, D]), C]);
        SplitRightColumn => "Split right column", Columns(&[A, B, Rows(&[C, D])]);
        SplitTopRow => "Split top row", Rows(&[Columns(&[A, D]), B, C]);
        SplitMiddleRow => "Split middle row", Rows(&[A, Columns(&[B, D]), C]);
        SplitBottomRow => "Split bottom row", Rows(&[A, B, Columns(&[C, D])]);
    }
    (4, Some("Main pane and a divided corner")) {
        LeftTopCorner => "Main left, split top right", Columns(&[A, Rows(&[Columns(&[B, D]), C])]);
        LeftBottomCorner => "Main left, split bottom right", Columns(&[A, Rows(&[B, Columns(&[C, D])])]);
        RightTopCorner => "Main right, split top left", Columns(&[Rows(&[Columns(&[B, D]), C]), A]);
        RightBottomCorner => "Main right, split bottom left", Columns(&[Rows(&[B, Columns(&[C, D])]), A]);
        TopLeftCorner => "Main top, split bottom left", Rows(&[A, Columns(&[Rows(&[B, D]), C])]);
        TopRightCorner => "Main top, split bottom right", Rows(&[A, Columns(&[B, Rows(&[C, D])])]);
        BottomLeftCorner => "Main bottom, split top left", Rows(&[Columns(&[Rows(&[B, D]), C]), A]);
        BottomRightCorner => "Main bottom, split top right", Rows(&[Columns(&[B, Rows(&[C, D])]), A]);
    }
    (4, Some("Staggered grid")) {
        TallTopLeft => "Taller at top left", Columns(&[Weighted(Vertical, TWO_THIRDS, &[A, D]), Weighted(Vertical, THIRD, &[B, C])]);
        TallTopRight => "Taller at top right", Columns(&[Weighted(Vertical, THIRD, &[A, D]), Weighted(Vertical, TWO_THIRDS, &[B, C])]);
        WideTopLeft => "Wider at top left", Rows(&[Weighted(Horizontal, TWO_THIRDS, &[A, D]), Weighted(Horizontal, THIRD, &[B, C])]);
        WideTopRight => "Wider at top right", Rows(&[Weighted(Horizontal, THIRD, &[A, D]), Weighted(Horizontal, TWO_THIRDS, &[B, C])]);
    }
}

impl PageLayout {
    /// Previous and next choices follow the order of the tray menu and wrap.
    pub fn adjacent(self, forward: bool) -> Self {
        let index = CATALOG
            .iter()
            .position(|&choice| choice == self)
            .expect("all presets are in the catalog");
        let step = if forward { 1 } else { CATALOG.len() - 1 };
        CATALOG[(index + step) % CATALOG.len()]
    }

    pub fn capacity(self) -> usize {
        self.definition().0
    }

    pub fn label(self) -> &'static str {
        self.definition().1
    }

    pub fn preview(self) -> Option<Layout> {
        self.definition().2?.build(&mut |slot| Some(slot as isize))
    }

    // Retain the current spatial order, including any manual swaps. When
    // growing a page, insert the new window in its designated arrival slot.
    pub(super) fn tree(self, ids: &[isize], new_id: Option<isize>) -> Layout {
        let mut existing = ids.iter();
        self.definition()
            .2
            .expect("fixed layout")
            .build(&mut |slot| {
                if slot < ids.len() {
                    existing.next().copied()
                } else if slot == ids.len() {
                    new_id
                } else {
                    None
                }
            })
            .expect("populated page")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_navigation_matches_every_tray_choice_in_both_directions() {
        let mut current = PageLayout::Automatic;
        for expected in GROUPS.iter().flat_map(|group| group.layouts) {
            let next = current.adjacent(true);
            assert_eq!(&next, expected);
            assert_eq!(next.adjacent(false), current);
            current = next;
        }
        assert_eq!(current.adjacent(true), PageLayout::Automatic);
        assert_eq!(PageLayout::Automatic.adjacent(false), current);
    }
}
