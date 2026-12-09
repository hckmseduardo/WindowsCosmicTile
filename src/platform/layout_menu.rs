//! Native tray layout selector. Preview the same split tree used on the display.
use super::{append, wide};
use cosmitile::{
    core::Rect,
    i18n::Language,
    pages::{PageLayout, GROUPS},
};
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};

const FIRST_LAYOUT_COMMAND: i32 = 300;

#[derive(Default)]
pub(super) struct LayoutMenu {
    choices: Vec<PageLayout>,
    bitmaps: Vec<HBITMAP>,
}

impl LayoutMenu {
    pub fn choice(&self, command: i32) -> Option<PageLayout> {
        let index = usize::try_from(command.checked_sub(FIRST_LAYOUT_COMMAND)?).ok()?;
        self.choices.get(index).copied()
    }

    pub unsafe fn populate(&mut self, menu: HMENU, current: PageLayout, language: Language) {
        self.add_choice(menu, PageLayout::Automatic, current, language);
        for (capacity, label) in [(2, "2 windows"), (3, "3 windows"), (4, "4 windows")] {
            let group_menu = CreatePopupMenu();
            for group in GROUPS.iter().filter(|group| group.capacity == capacity) {
                let parent = if let Some(label) = group.submenu {
                    let family_menu = CreatePopupMenu();
                    add_submenu(
                        group_menu,
                        family_menu,
                        language.text(label),
                        group.layouts.contains(&current),
                    );
                    family_menu
                } else {
                    group_menu
                };
                for &layout in group.layouts {
                    self.add_choice(parent, layout, current, language);
                }
            }
            add_submenu(
                menu,
                group_menu,
                language.text(label),
                current != PageLayout::Automatic && current.capacity() == capacity,
            );
        }
    }

    unsafe fn add_choice(
        &mut self,
        menu: HMENU,
        layout: PageLayout,
        current: PageLayout,
        language: Language,
    ) {
        let id = FIRST_LAYOUT_COMMAND as usize + self.choices.len();
        self.choices.push(layout);
        append(menu, id, language.text(layout.label()), layout == current);

        if let Some(bitmap) = thumbnail(layout) {
            let info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP,
                hbmpItem: bitmap,
                ..Default::default()
            };
            SetMenuItemInfoW(menu, id as u32, 0, &info);
            self.bitmaps.push(bitmap);
        }
    }
}

unsafe fn add_submenu(parent: HMENU, child: HMENU, title: &str, checked: bool) {
    let flags = MF_POPUP | if checked { MF_CHECKED } else { 0 };
    AppendMenuW(parent, flags, child as usize, wide(title).as_ptr());
}

unsafe fn thumbnail(layout: PageLayout) -> Option<HBITMAP> {
    let tree = layout.preview()?;
    let height = GetSystemMetrics(SM_CYMENUCHECK).max(18);
    let width = height * 5 / 3;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        return None;
    }
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (width * height) as usize);
    // Classic popup menus can blit the bitmap without alpha blending.
    // Give the separators their own opaque system color on both render paths.
    let opaque = |rgb: u32| 0xff000000 | (rgb & 0xff) << 16 | (rgb & 0xff00) | (rgb >> 16 & 0xff);
    pixels.fill(opaque(GetSysColor(COLOR_MENU)));
    let ink = opaque(GetSysColor(COLOR_MENUTEXT));
    for frame in tree
        .frames(Rect::new(1, 2, width - 4, height - 4), 1)
        .values()
    {
        for y in frame.y..frame.bottom() {
            let start = (y * width + frame.x) as usize;
            pixels[start..start + frame.w as usize].fill(ink);
        }
    }
    Some(bitmap)
}

impl Drop for LayoutMenu {
    fn drop(&mut self) {
        for bitmap in self.bitmaps.drain(..) {
            unsafe {
                DeleteObject(bitmap);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_choices_have_localized_labels_thumbnails_and_an_unambiguous_active_path() {
        unsafe fn inspect(
            menu: HMENU,
            choices: &LayoutMenu,
            active: PageLayout,
            seen: &mut Vec<PageLayout>,
        ) -> bool {
            let mut contains_active = false;
            for index in 0..GetMenuItemCount(menu) {
                let mut title = [0u16; 128];
                let mut info = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_BITMAP | MIIM_ID | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING,
                    dwTypeData: title.as_mut_ptr(),
                    cch: title.len() as u32,
                    ..Default::default()
                };
                assert_ne!(GetMenuItemInfoW(menu, index as u32, 1, &mut info), 0);
                let selected = if info.hSubMenu.is_null() {
                    let layout = choices.choice(info.wID as i32).unwrap();
                    assert_eq!(
                        String::from_utf16(&title[..info.cch as usize]).unwrap(),
                        Language::Portuguese.text(layout.label())
                    );
                    assert_eq!(info.hbmpItem.is_null(), layout == PageLayout::Automatic);
                    assert!(!seen.contains(&layout));
                    seen.push(layout);
                    layout == active
                } else {
                    inspect(info.hSubMenu, choices, active, seen)
                };
                assert_eq!(info.fState & MFS_CHECKED != 0, selected);
                contains_active |= selected;
            }
            contains_active
        }

        unsafe {
            let menu = CreatePopupMenu();
            let mut choices = LayoutMenu::default();
            let active = PageLayout::SplitMiddleColumn;
            choices.populate(menu, active, Language::Portuguese);
            let mut seen = Vec::new();
            assert!(inspect(menu, &choices, active, &mut seen));
            assert_eq!(seen.len(), 38);
            assert!(choices.choice(202).is_none());
            assert_ne!(DestroyMenu(menu), 0);
        }
    }
}
