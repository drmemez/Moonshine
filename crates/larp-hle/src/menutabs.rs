//! Tab headers along the top of a menu. The title switches them with LB and
//! RB only, so the widgets the mouse can hover to select never include them.
//! A click on one is found by its shape instead: a row of like-sized widgets
//! side by side in the menu's top part. The tab already selected is the one
//! drawn unlike all the others.

/// x, y, width, height, in the menu's own units.
pub(crate) type Rect = [f32; 4];

/// A widget of a row that may be tabs: where it is, and a summary of what of
/// it is drawn (its visible parts), which tells the selected tab apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tab {
    pub rect: Rect,
    pub look: u32,
}

/// A click on a row of tabs: the tab under the cursor and the one selected,
/// counted left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TabRow {
    pub count: usize,
    pub clicked: usize,
    pub selected: Option<usize>,
}

impl TabRow {
    /// LB (negative) or RB presses from the selected tab to the clicked one.
    pub(crate) fn steps(&self) -> Option<i32> {
        self.selected.map(|selected| self.clicked as i32 - selected as i32)
    }
}

const FEWEST: usize = 2;
const MOST: usize = 12;
/// The row's middle lies in this top share of the menu...
const TOP_SHARE: f32 = 0.3;
/// ...and it is no taller than this share of it.
const TALLEST_SHARE: f32 = 0.12;
/// Tabs differ in height or top by this share of the first one's height, at most.
const ALIGN_SHARE: f32 = 0.25;
/// No tab is narrower than this share of the menu, or this many times
/// narrower than the widest.
const NARROWEST_SHARE: f32 = 0.02;
const WIDTH_SPREAD: f32 = 4.0;
/// The row spans this share of the menu's width at least.
const SPAN_SHARE: f32 = 0.15;

/// The click at (`px`, `py`) if `tabs` (sorted here, left to right) are a
/// row of tabs in `menu` and the point is on one of them.
pub(crate) fn tab_row(tabs: &mut [Tab], menu: Rect, px: f32, py: f32) -> Option<TabRow> {
    let [_, my, mw, mh] = menu;
    if !(FEWEST..=MOST).contains(&tabs.len()) || mw <= 0.0 || mh <= 0.0 {
        return None;
    }
    tabs.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    let [_, top, _, height] = tabs[0].rect;
    if height <= 0.0 {
        return None;
    }
    let slack = ALIGN_SHARE * height;
    let (mut narrowest, mut widest) = (f32::MAX, 0.0f32);
    for (at, tab) in tabs.iter().enumerate() {
        let [x, y, w, h] = tab.rect;
        if w < NARROWEST_SHARE * mw || (h - height).abs() > slack || (y - top).abs() > slack {
            return None;
        }
        if let Some(prev) = at.checked_sub(1).map(|p| tabs[p].rect)
            && x < prev[0] + prev[2] * 0.5
        {
            return None;
        }
        narrowest = narrowest.min(w);
        widest = widest.max(w);
    }
    let last = tabs[tabs.len() - 1].rect;
    let middle = (top + height * 0.5 - my) / mh;
    if widest > narrowest * WIDTH_SPREAD
        || !(0.0..=TOP_SHARE).contains(&middle)
        || height > TALLEST_SHARE * mh
        || last[0] + last[2] - tabs[0].rect[0] < SPAN_SHARE * mw
    {
        return None;
    }
    const EPS: f32 = 0.001;
    let clicked = tabs.iter().position(|tab| {
        let [x, y, w, h] = tab.rect;
        px >= x - EPS && px <= x + w + EPS && py >= y - EPS && py <= y + h + EPS
    })?;
    Some(TabRow { count: tabs.len(), clicked, selected: odd_one_out(tabs) })
}

/// The one tab whose look no other shares, while all the others share one.
fn odd_one_out(tabs: &[Tab]) -> Option<usize> {
    if tabs.len() < 3 {
        // Two that differ: either could be the selected one.
        return None;
    }
    let unlike = |at: usize| tabs.iter().enumerate().all(|(other, tab)| other == at || tab.look != tabs[at].look);
    let odd: Vec<usize> = (0..tabs.len()).filter(|&at| unlike(at)).collect();
    let [only] = odd[..] else { return None };
    let common = tabs[(only + 1) % tabs.len()].look;
    tabs.iter().enumerate().all(|(at, tab)| at == only || tab.look == common).then_some(only)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENU: Rect = [0.0, 0.0, 1920.0, 1080.0];

    fn row(xs: &[f32], selected: usize) -> Vec<Tab> {
        xs.iter()
            .enumerate()
            .map(|(at, &x)| Tab { rect: [x, 60.0, 180.0, 48.0], look: if at == selected { 7 } else { 5 } })
            .collect()
    }

    #[test]
    fn a_click_on_a_tab_gives_the_steps_from_the_selected_one() {
        let mut tabs = row(&[200.0, 400.0, 600.0, 800.0, 1000.0], 1);
        let hit = tab_row(&mut tabs, MENU, 850.0, 80.0).unwrap();
        assert_eq!(hit, TabRow { count: 5, clicked: 3, selected: Some(1) });
        assert_eq!(hit.steps(), Some(2));
        let mut tabs = row(&[200.0, 400.0, 600.0, 800.0, 1000.0], 4);
        assert_eq!(tab_row(&mut tabs, MENU, 250.0, 80.0).unwrap().steps(), Some(-4));
        assert_eq!(tab_row(&mut tabs, MENU, 1050.0, 80.0).unwrap().steps(), Some(0));
    }

    #[test]
    fn tabs_count_left_to_right_whatever_order_the_menu_holds_them_in() {
        let mut tabs = row(&[600.0, 200.0, 1000.0, 400.0, 800.0], 0);
        // The selected one (look 7) sits at x 600: third from the left.
        let hit = tab_row(&mut tabs, MENU, 250.0, 80.0).unwrap();
        assert_eq!((hit.clicked, hit.selected), (0, Some(2)));
    }

    #[test]
    fn between_tabs_or_off_the_row_is_no_click() {
        let mut tabs = row(&[200.0, 400.0, 600.0], 0);
        assert_eq!(tab_row(&mut tabs, MENU, 390.0, 80.0), None);
        assert_eq!(tab_row(&mut tabs, MENU, 450.0, 200.0), None);
    }

    #[test]
    fn rows_that_are_not_tabs_are_left_alone() {
        // Low on the screen: a footer of buttons.
        let mut low: Vec<Tab> = row(&[200.0, 400.0, 600.0], 0);
        low.iter_mut().for_each(|t| t.rect[1] = 980.0);
        assert_eq!(tab_row(&mut low, MENU, 250.0, 1000.0), None);
        // Tall: two columns of a page.
        let mut tall = vec![
            Tab { rect: [100.0, 100.0, 800.0, 900.0], look: 1 },
            Tab { rect: [1000.0, 100.0, 800.0, 900.0], look: 1 },
        ];
        assert_eq!(tab_row(&mut tall, MENU, 200.0, 200.0), None);
        // An icon beside its label: one far narrower than the other.
        let mut icon = vec![
            Tab { rect: [200.0, 60.0, 30.0, 48.0], look: 1 },
            Tab { rect: [240.0, 60.0, 300.0, 48.0], look: 1 },
        ];
        assert_eq!(tab_row(&mut icon, MENU, 210.0, 80.0), None);
        // Stacked, not side by side.
        let mut stacked = vec![
            Tab { rect: [200.0, 60.0, 180.0, 48.0], look: 1 },
            Tab { rect: [250.0, 64.0, 180.0, 48.0], look: 1 },
        ];
        assert_eq!(tab_row(&mut stacked, MENU, 260.0, 80.0), None);
        // One alone, or a short span.
        assert_eq!(tab_row(&mut row(&[200.0], 0), MENU, 250.0, 80.0), None);
        let mut short = vec![
            Tab { rect: [200.0, 60.0, 60.0, 48.0], look: 1 },
            Tab { rect: [262.0, 60.0, 60.0, 48.0], look: 1 },
        ];
        assert_eq!(tab_row(&mut short, MENU, 210.0, 80.0), None);
    }

    #[test]
    fn the_selected_tab_is_known_only_when_it_alone_looks_different() {
        let looks = |looks: &[u32]| -> Vec<Tab> {
            looks.iter().enumerate().map(|(at, &look)| Tab { rect: [at as f32 * 200.0, 0.0, 1.0, 1.0], look }).collect()
        };
        assert_eq!(odd_one_out(&looks(&[5, 5, 7, 5])), Some(2));
        assert_eq!(odd_one_out(&looks(&[7, 5, 5])), Some(0));
        assert_eq!(odd_one_out(&looks(&[5, 5, 5])), None);
        assert_eq!(odd_one_out(&looks(&[5, 6, 7])), None);
        assert_eq!(odd_one_out(&looks(&[5, 7, 7, 6])), None);
        assert_eq!(odd_one_out(&looks(&[5, 7])), None);
        let mut tabs = row(&[200.0, 400.0, 600.0], 0);
        tabs.iter_mut().for_each(|t| t.look = 5);
        let hit = tab_row(&mut tabs, MENU, 450.0, 80.0).unwrap();
        assert_eq!((hit.clicked, hit.selected, hit.steps()), (1, None, None));
    }
}
