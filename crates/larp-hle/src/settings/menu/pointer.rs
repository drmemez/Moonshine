//! The mouse on the settings menu. Moving over a row selects it; a left
//! click takes its next choice and a right click its previous one, as Enter,
//! Right or Left, and Enter would from the keyboard; on a row with no
//! choices (a key to bind, a reset) a click is Enter. The wheel moves the
//! selection, or the choice while one is being picked. A click on a page's
//! name in the title opens it. The first-person slider keeps its own
//! dragging (`fov`), and nothing here acts while a key is being bound.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};

use super::{
    BACK, CONFIRM, COLUMNS, CONTROLS_PAGE, DOWN, LEFT, PAGE_NAMES, RIGHT, State, UP, VISIBLE,
    act_on, control_rows, fov, mnk, on_page, overlay,
};
use crate::settings::RUN_OUTPUT;
use larp_game::settings::Target;

/// The panel's row of the first option: title, limiter, page line, rule.
const FIRST_ROW: usize = 4;
/// One notch of a wheel, in `WM_MOUSEWHEEL` units.
const NOTCH: i32 = 120;

#[derive(Default)]
pub(super) struct Pointer {
    at: Option<[f32; 2]>,
    left: bool,
    right: bool,
    wheel: i32,
    /// The mouse acted on the menu since the keyboard or a pad last did:
    /// the hint line names the mouse's moves.
    pub(super) used: bool,
}

/// Whether the menu changed: the caller draws it again.
pub(super) fn mouse(s: &mut State) -> bool {
    // SAFETY: the held bits only, never the press latch the title reads.
    let (left, right) = unsafe {
        (GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0, GetAsyncKeyState(i32::from(VK_RBUTTON)) < 0)
    };
    let p = &mut s.menu.pointer;
    // A button already down when the menu opened, a shot being fired say,
    // clicks nothing: presses count once the pointer has been seen.
    let seen = p.at.is_some();
    let click_left = left && !std::mem::replace(&mut p.left, left) && seen;
    let click_right = right && !std::mem::replace(&mut p.right, right) && seen;
    p.wheel += mnk::take_menu_wheel();
    let notches = p.wheel / NOTCH;
    p.wheel -= notches * NOTCH;
    if s.menu.rebind.is_some() || s.menu.slider.as_ref().is_some_and(fov::Slider::dragging) {
        return false;
    }
    if notches != 0 {
        s.menu.pointer.used = true;
        return wheel(s, notches);
    }
    let Some(at) = fov::cursor() else {
        return false;
    };
    // Where the pointer rests when the menu opens selects nothing.
    let moved = s.menu.pointer.at.replace(at).is_some_and(|was| was != at);
    if !moved && !click_left && !click_right {
        return false;
    }
    let output = RUN_OUTPUT.lock().unwrap_or_else(|e| e.into_inner()).size;
    let Some((row, column)) = overlay::menu_point(output, at) else {
        return false;
    };
    let changed = point(s, row, column, click_left, click_right);
    s.menu.pointer.used |= changed;
    changed
}

/// Wheel notches, away from you positive: the selection, or the choice
/// being picked, moves up for each.
fn wheel(s: &mut State, notches: i32) -> bool {
    let step = if notches > 0 { UP } else { DOWN };
    for _ in 0..notches.unsigned_abs().min(VISIBLE as u32) {
        act_on(s, step);
    }
    true
}

/// The pointer moved to, or clicked on, panel row `row` at `column`.
fn point(s: &mut State, row: usize, column: f32, click_left: bool, click_right: bool) -> bool {
    if row == 0 {
        return click_left && open_page(s, column);
    }
    let page = s.menu.page;
    let Some(index) = row
        .checked_sub(FIRST_ROW)
        .filter(|&slot| slot < VISIBLE)
        .map(|slot| s.menu.top[page] + slot)
        .filter(|&index| index < count(s, page))
    else {
        return false;
    };
    let selected = s.menu.cursor[page] == index;
    let click = click_left || click_right;
    if click && slider(s, page, index) {
        return false;
    }
    if s.menu.edit.is_some() && !selected {
        if !click {
            return false;
        }
        act_on(s, BACK);
    }
    if !click {
        if selected || s.menu.edit.is_some() {
            return false;
        }
        s.menu.cursor[page] = index;
        return true;
    }
    s.menu.cursor[page] = index;
    if s.menu.edit.is_none() {
        act_on(s, CONFIRM);
    }
    if s.menu.edit.is_some() {
        act_on(s, if click_left { RIGHT } else { LEFT });
        act_on(s, CONFIRM);
    }
    true
}

/// Opens the page whose name is at `column` in the title, as `title_bar`
/// lays them out from the right.
fn open_page(s: &mut State, column: f32) -> bool {
    let mut start = COLUMNS - PAGE_NAMES.iter().map(|name| name.len() as u16 + 3).sum::<u16>();
    for (page, name) in PAGE_NAMES.iter().enumerate() {
        let end = start + name.len() as u16 + 2;
        if (f32::from(start)..f32::from(end)).contains(&column) {
            if page == s.menu.page {
                return false;
            }
            if s.menu.edit.is_some() {
                act_on(s, BACK);
            }
            s.menu.page = page;
            return true;
        }
        start = end + 1;
    }
    false
}

fn count(s: &State, page: usize) -> usize {
    if page == CONTROLS_PAGE { control_rows(s).len() } else { on_page(s, page).len() }
}

fn slider(s: &State, page: usize, index: usize) -> bool {
    page != CONTROLS_PAGE
        && on_page(s, page).get(index).is_some_and(|&o| s.opts[o].def.target == Target::FirstPersonFov)
}

#[cfg(test)]
mod tests {
    use super::super::{Menu, PICTURE_PAGE, file};
    use super::*;

    /// A menu whose choices are saved to a file of the test's own.
    fn menu(name: &str) -> State {
        let path = std::env::temp_dir().join(format!("larp-pointer-{}-{name}.ini", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut s = State {
            path,
            file: file::File::parse(""),
            opts: Vec::new(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        };
        s.opts = crate::settings::options(&s.path, &s.file);
        s
    }

    fn row_of(s: &State, key: &str) -> (usize, usize) {
        let list = on_page(s, PICTURE_PAGE);
        let index = list.iter().position(|&o| s.opts[o].def.key == key).unwrap();
        assert!(index < VISIBLE, "{key} is on the first screen");
        (FIRST_ROW + index, list[index])
    }

    #[test]
    fn moving_over_a_row_selects_it_and_clicks_step_its_choice() {
        let mut s = menu("click");
        let (row, o) = row_of(&s, "frame_rate");
        assert!(point(&mut s, row, 10.0, false, false));
        assert_eq!(s.menu.cursor[PICTURE_PAGE], row - FIRST_ROW);
        assert!(!point(&mut s, row, 12.0, false, false), "the same row again changes nothing");
        let before = s.opts[o].wanted;
        assert!(point(&mut s, row, 40.0, true, false));
        assert!(s.menu.edit.is_none());
        let after = s.opts[o].wanted;
        assert_ne!(after, before);
        assert!(point(&mut s, row, 40.0, false, true));
        assert_eq!(s.opts[o].wanted, before);
        // Off the option rows, or below the last one, nothing happens.
        assert!(!point(&mut s, 2, 10.0, true, false));
        assert!(!point(&mut s, FIRST_ROW + VISIBLE, 10.0, true, false));
        let _ = std::fs::remove_file(&s.path);
    }

    #[test]
    fn a_choice_being_picked_keeps_the_selection_until_a_click() {
        let mut s = menu("edit");
        let (first, _) = row_of(&s, "display_mode");
        let (other, o) = row_of(&s, "frame_rate");
        point(&mut s, first, 10.0, false, false);
        act_on(&mut s, CONFIRM);
        assert!(s.menu.edit.is_some());
        assert!(!point(&mut s, other, 10.0, false, false));
        assert_eq!(s.menu.cursor[PICTURE_PAGE], first - FIRST_ROW);
        let before = s.opts[o].wanted;
        assert!(point(&mut s, other, 10.0, true, false));
        assert_eq!(s.menu.cursor[PICTURE_PAGE], other - FIRST_ROW);
        assert!(s.menu.edit.is_none());
        assert_ne!(s.opts[o].wanted, before);
        let _ = std::fs::remove_file(&s.path);
    }

    #[test]
    fn the_wheel_moves_the_selection_and_page_names_open_their_page() {
        let mut s = menu("wheel");
        assert!(wheel(&mut s, -2));
        assert_eq!(s.menu.cursor[PICTURE_PAGE], 2);
        assert!(wheel(&mut s, 1));
        assert_eq!(s.menu.cursor[PICTURE_PAGE], 1);
        let start = COLUMNS - PAGE_NAMES.iter().map(|name| name.len() as u16 + 3).sum::<u16>();
        let controls = f32::from(start) + PAGE_NAMES[..CONTROLS_PAGE].iter().map(|n| n.len() as f32 + 3.0).sum::<f32>() + 1.0;
        assert!(point(&mut s, 0, controls, true, false));
        assert_eq!(s.menu.page, CONTROLS_PAGE);
        assert!(!point(&mut s, 0, controls, true, false), "already open");
        assert!(point(&mut s, 0, f32::from(start) + 1.0, true, false));
        assert_eq!(s.menu.page, PICTURE_PAGE);
        assert!(!point(&mut s, 0, 3.0, true, false), "the word Settings is no page");
    }
}
