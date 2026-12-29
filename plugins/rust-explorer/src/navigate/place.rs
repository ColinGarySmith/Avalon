//! A working view belongs to a history entry, including when that tab is parked.
use crate::*;
use super::{cur_dir, put};

fn active_list() -> Option<HWND> {
    if desk() || recycle::visible() { return None; }
    let list = ST.with_borrow(|st| st.list);
    (!list.is_null()).then_some(list)
}

fn tab_scroll() -> Option<TabScroll> {
    let list = active_list()?;
    match put(list, LVM_GETVIEW, 0, 0) as u32 {
        LV_VIEW_DETAILS => Some(TabScroll::DetailsTop(put(list, LVM_GETTOPINDEX, 0, 0) as i32)),
        LV_VIEW_ICON => {
            let mut origin = POINT { x: 0, y: 0 };
            (put(list, LVM_GETORIGIN, 0, &mut origin as *mut _ as isize) != 0).then_some(TabScroll::IconY(origin.y))
        }
        _ => None,
    }
}

pub(crate) fn save_tab_view() {
    let scroll = tab_scroll();
    let query = ui::search_query();
    let paths = (!desk() && !recycle::visible() && (query.is_some() || cur_dir().is_absolute()) && !in_zip()).then(|| selected().2);
    let anchor = if let Some(TabScroll::DetailsTop(row)) = scroll {
        ST.with_borrow(|st| st.rows.get(row as usize).filter(|r| !r.hdr).map(|r| r.name.clone()))
    } else { None };
    let nav_style = (cfg!(feature="shell-preview") && !desk() && !ST.with_borrow(|s| s.thumbs)).then(menus::quicknav::hold::style);
    let cascade = menus::quicknav::hold::departing().or_else(|| {
        let dir = cur_dir();
        menus::quicknav::branch_target().filter(|p| p != &dir && (p.starts_with(&dir) || this_pc(&dir)))
    });
    let place = if recycle::visible() { recycle::save_place() } else {
        Place { cascade, nav_style, scroll, anchor, selected: paths, query, scope: Some(ui::search_scope()), ..Default::default() }
    };
    ST.with_borrow_mut(|st| if let Some(tab) = st.tabs.get_mut(st.active) {
        tab.places.insert(tab.trail.pos, place);
    });
}

// Keep one finished result list per inactive tab. A partial scan must resume
// from a fresh generation, otherwise late batches could populate another tab.
pub(super) fn leave_tab(h: HWND) {
    save_tab_view();
    if ui::searching() && !finding::search_live() {
        let mut title = [0u16; 2048];
        let n = unsafe { GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
        ST.with_borrow_mut(|st| {
            st.tabs[st.active].results = Some((st.rows.clone(), String::from_utf16_lossy(&title[..n])));
        });
    }
}

pub(crate) fn restore_details_top(list: HWND, target: i32) {
    let count = put(list, LVM_GETITEMCOUNT, 0, 0) as i32;
    if count <= 0 { return; }
    let current = put(list, LVM_GETTOPINDEX, 0, 0) as i32;
    let target = target.clamp(0, count - 1);
    if current == target { return; }
    // Make row zero visible first so Ensuring the last row of the target page
    // moves by the same amount in either direction.
    let per_page = (put(list, LVM_GETCOUNTPERPAGE, 0, 0) as i32).max(1);
    put(list, LVM_ENSUREVISIBLE, 0, 0);
    let last = target.saturating_add(per_page - 1).min(count - 1);
    put(list, LVM_ENSUREVISIBLE, last as usize, 0);
}

pub(super) fn restore_icon_y(list: HWND, target_y: i32) {
    let mut now = POINT { x: 0, y: 0 };
    if put(list, LVM_GETORIGIN, 0, &mut now as *mut _ as isize) == 0 { return; }
    // Under ComCtl32 v6 (rust-explorer's manifest), LVM_GETORIGIN grows positively as the view scrolls down.
    let dy = target_y.saturating_sub(now.y);
    if dy != 0 { put(list, LVM_SCROLL, 0, dy as isize); }
}

pub(super) fn restore_tab_scroll(list: HWND, scroll: TabScroll) {
    let view = put(list, LVM_GETVIEW, 0, 0) as u32;
    match (view, scroll) {
        (LV_VIEW_DETAILS, TabScroll::DetailsTop(top)) => restore_details_top(list, top),
        (LV_VIEW_ICON, TabScroll::IconY(y)) => restore_icon_y(list, y),
        _ => {}
    }
}

#[cfg(test)]
pub(crate) fn restore_tab_view(i: usize) {
    let place = ST.with_borrow_mut(|st| {
        let tab = &mut st.tabs[i];
        tab.places.remove(&tab.trail.pos)
    });
    if let Some(place) = place { restore_rows(place); }
}

pub(crate) fn restore_rows(place: Place) {
    if let Some(paths) = place.selected { unsafe { apply_selection(&paths, true); } }
    if let (Some(list), Some(scroll)) = (active_list(), place.scroll) {
        let scroll = match (scroll, place.anchor) {
            (TabScroll::DetailsTop(index), Some(name)) => ST.with_borrow(|st| {
                let same = st.rows.get(index as usize).is_some_and(|r| r.name == name);
                if same { return scroll; }
                let at = st.rows.iter().position(|r| !r.hdr && r.name == name).map_or(index, |i| i as i32);
                TabScroll::DetailsTop(at)
            }),
            _ => scroll,
        };
        restore_tab_scroll(list, scroll);
    }
}

pub(crate) fn resume(h: HWND, i: usize) {
    let (place, results) = ST.with_borrow_mut(|st| {
        let t = &mut st.tabs[i];
        (t.places.remove(&t.trail.pos).unwrap_or_default(), t.results.take())
    });
    if recycle::visible() { unsafe { recycle::restore_place(place); } return; }
    if let Some(mode) = place.nav_style { menus::quicknav::hold::restore(h,mode); }
    if let Some(scope) = place.scope { ui::set_search_scope(scope); }
    if let Some(q) = place.query.as_deref() {
        finding::resume_search(h, q, results);
        if finding::search_live() {
            finding::defer_restore(place);
            return;
        }
    }
    let cascade=place.cascade.clone();
    restore_rows(place);
    if let Some(dir)=cascade { unsafe { menus::quicknav::reopen(h,dir); } }
}

pub(crate) fn refresh_view(h: HWND) {
    if recycle::visible() { unsafe { recycle::refresh(); } return; }
    if desk() { reload(h); return; }
    let i = ST.with_borrow(|st| st.active);
    save_tab_view();
    if !ui::searching() {
        unsafe { menus::quicknav::trail::close_overlay(); }
        reload(h);
    }
    resume(h, i);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visiting_another_tab_cannot_change_back_or_forward() {
        let mut a = Tab::new("A".into());
        a.set_dir("B".into());
        let mut b = Tab::new(a.dir.clone());
        b.set_dir("C".into());
        assert_eq!(a.trail.back(), Some("A".into()));
        assert_eq!(b.trail.back(), Some("B".into()));
        assert_eq!(a.trail.forward(), Some("B".into()));
        assert_eq!(b.trail.forward(), Some("C".into()));
    }

    #[test]
    fn a_branch_cannot_reuse_the_old_forward_selection_or_query() {
        let mut tab = Tab::new("A".into());
        tab.set_dir("B".into());
        tab.places.insert(1, Place { query: Some("old".into()), ..Place::default() });
        tab.trail.back();
        tab.dir = "A".into();
        tab.set_dir("C".into());
        assert!(tab.places.is_empty());
        assert_eq!(tab.trail.forward(), None);
    }
}
