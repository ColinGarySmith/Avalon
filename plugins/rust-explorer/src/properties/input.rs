use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows_sys::Win32::UI::{Controls::EM_SETSEL, Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent}};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Action { Page(usize), Attribute(usize), Close, Cancel, Apply, Ok, Extra, Pin, Copy, Refresh, Name, Prev, Next }

impl Sheet {
    pub(super) fn tabs(&self) -> Vec<usize> {
        if self.paths.borrow().len() > 1 { return vec![0,5]; }
        if self.meta().is_some_and(|m| m.is_dir()) { vec![0,1,2,3,4] } else { vec![0,1,2,3] }
    }

    pub(super) fn area(&self, action: Action) -> RECT {
        let sc = |n| self.px(n);
        let r = |a,b,c,d| rc(sc(a), sc(b), sc(c), sc(d));
        match action {
            Action::Page(i) => {
                let tabs = self.tabs();
                let step = (WIDTH - 16) / tabs.len() as i32;
                let x = 8 + tabs.iter().position(|&n| n == i).unwrap_or(0) as i32 * step;
                r(x, 32, x+step, 58)
            }
            Action::Name => r(63, 75, WIDTH-17, 102),
            Action::Close => r(WIDTH-37, 1, WIDTH-1, 29),
            Action::Ok => r(222, 404, 302, 432),
            Action::Cancel => r(308, 404, 388, 432),
            Action::Apply => r(394, 404, 474, 432),
            Action::Attribute(i) => {
                let x = 128 + (i%2) as i32 * 134;
                let y = 337 + (i/2) as i32 * 25;
                r(x, y, x+130, y+24)
            }
            Action::Extra => r(385, 337, 475, 361),
            Action::Copy => r(16, 404, 127, 432),
            Action::Refresh => r(134, 404, 168, 432),
            Action::Pin => r(17, 176, 296, 205),
            Action::Prev => r(389, 341, 426, 367),
            Action::Next => r(432, 341, 473, 367),
        }
    }

    pub(super) fn actions(&self) -> Vec<Action> {
        let mut out = self.tabs().into_iter().map(Action::Page).collect::<Vec<_>>();
        match self.tab.get() {
            0 => {
                if self.editable() {
                    out.push(Action::Name);
                    out.extend((0..2).map(Action::Attribute));
                }
                if self.meta().is_some() && self.paths.borrow().len() == 1 && self.path().parent().is_some() { out.push(Action::Extra); }
            }
            4 if self.pin.get().is_some() => out.push(Action::Pin),
            5 if self.editable() => out.extend([Action::Attribute(2), Action::Attribute(3)]),
            1..=3 | 5 => {
                if self.scroll.get() > 0 { out.push(Action::Prev); }
                if self.scroll.get() + 9 < self.extras.borrow().len() + usize::from(self.tab.get() == 3) { out.push(Action::Next); }
            }
            _ => {}
        }
        out.extend([Action::Copy, Action::Refresh, Action::Ok, Action::Cancel]);
        if self.dirty() { out.push(Action::Apply); }
        out.push(Action::Close);
        out
    }

    unsafe fn edit_text(&self) -> String {
        let mut buf = [0u16; 1024];
        GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32);
        model::text16(&buf)
    }

    pub(super) fn dirty(&self) -> bool {
        self.editable() && (self.changed.get() != 0 || unsafe { self.edit_text() } != model::name(&self.path()))
    }

    unsafe fn apply(&self, h: HWND, close: bool) {
        if !self.dirty() { if close { DestroyWindow(h); } return; }
        let Some(meta) = self.meta() else { return };
        let (path, text, changed) = (self.path(), self.edit_text(), self.changed.get());
        self.close_after.set(close);
        self.error.borrow_mut().clear();
        let pending: Pending = Arc::new(Mutex::new(None));
        self.waiting.replace(Some(pending.clone()));
        EnableWindow(self.edit, 0);
        SetTimer(h, 1, 100, None);
        std::thread::spawn(move || {
            let result = model::save(&path, &meta, &text, changed);
            *pending.lock().unwrap() = Some(result);
        });
    }

    unsafe fn page(&self, tab: usize) {
        self.tab.set(tab);
        self.scroll.set(0);
        self.active.set(false);
        self.extras.borrow_mut().clear();
        let path = self.path();
        match tab {
            1 | 2 => {
                self.active.set(true);
                let mask = 1usize << tab;
                if self.requested.get() & mask == 0 {
                    self.requested.set(self.requested.get() | mask);
                    inspect::fetch(self.work.borrow().clone(), tab, path);
                }
            }
            3 => {
                self.extras.replace(undo::previous_versions(&path).into_iter().map(|(time, len)| (date_text(time), model::exact(len))).collect());
            }
            4 => {
                self.pin.set(ui::pin_action(&path));
            }
            5 if self.paths.borrow().len() > 1 => {
                self.extras.replace(self.paths.borrow().iter().map(|p| (model::name(p), p.display().to_string())).collect());
            }
            _ => {}
        }
        if tab != 0 && GetFocus() == self.edit { SetFocus(GetParent(self.edit)); }
        ShowWindow(self.edit, if tab == 0 && self.editable() { SW_SHOWNA } else { SW_HIDE });
    }

    unsafe fn run(&self, h: HWND, action: Action) {
        if self.waiting.borrow().is_some() { return; }
        self.error.borrow_mut().clear();
        match action {
            Action::Close | Action::Cancel => { DestroyWindow(h); return; }
            Action::Name => { SetFocus(self.edit); SendMessageW(self.edit, EM_SETSEL, 0, -1); }
            Action::Page(i) => { self.page(i); if self.active.get() { SetTimer(h, 1, 150, None); } }
            Action::Attribute(i) if self.editable() => self.changed.set(self.changed.get() ^ model::FLAGS[i]),
            Action::Apply | Action::Ok => { self.apply(h, action == Action::Ok); return; }
            Action::Copy => {
                let text = self.summary();
                if let Err(e) = sh::clip_text(h, &text) { self.error.replace(e.message()); }
            }
            Action::Refresh if !self.dirty() => {
                let page = self.tab.get();
                self.refresh(h);
                if page != 0 { self.page(page); }
            }
            Action::Extra if self.tab.get() == 0 => self.page(5),
            Action::Extra => self.page(0),
            Action::Pin => {
                if let Some(action) = self.pin.get() {
                    edit_pin(self.owner, &self.path(), action);
                    self.pin.set(ui::pin_action(&self.path()));
                }
            }
            Action::Next => self.scroll.set((self.scroll.get()+9).min(self.extras.borrow().len().saturating_sub(1))),
            Action::Prev => self.scroll.set(self.scroll.get().saturating_sub(9)),
            _ => {}
        }
        InvalidateRect(h, ptr::null(), 0);
    }

    pub(super) unsafe fn message(&self, h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
        let hit = || self.actions().into_iter().find(|&a| inside(&self.area(a), lp as i16 as i32, (lp >> 16) as i16 as i32));
        match msg {
            WM_MOUSEMOVE => {
                let on = hit();
                if self.hot.replace(on) != on {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, ..Default::default() };
                    TrackMouseEvent(&mut t);
                    InvalidateRect(h, ptr::null(), 0);
                }
            }
            WM_MOUSELEAVE => { self.hot.set(None); InvalidateRect(h, ptr::null(), 0); }
            WM_LBUTTONDOWN => {
                let a = hit();
                SetFocus(h);
                self.key.set(None);
                self.pressed.set(a);
                if a.is_some() { SetCapture(h); }
                InvalidateRect(h, ptr::null(), 0);
            }
            WM_LBUTTONUP => {
                let prev = self.pressed.take();
                if GetCapture() == h { ReleaseCapture(); }
                if let Some(a) = prev.filter(|a| Some(*a) == hit()) { self.run(h, a); }
            }
            WM_CAPTURECHANGED => self.pressed.set(None),
            WM_MOUSEWHEEL if self.tab.get() != 0 => {
                let dy = if (wp >> 16) as i16 > 0 { -3 } else { 3 };
                self.scroll.set((self.scroll.get() as i32 + dy).clamp(0, (self.extras.borrow().len()+usize::from(self.tab.get() == 3)).saturating_sub(9) as i32) as usize);
                InvalidateRect(h, ptr::null(), 0);
            }
            WM_SETFOCUS | WM_KILLFOCUS => { InvalidateRect(h, ptr::null(), 0); }
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
        0
    }
}

pub(crate) fn route(msg: &MSG) -> bool {
    unsafe {
        if msg.hwnd.is_null() || OPEN.with_borrow(HashMap::is_empty) { return false; }
        let h = GetAncestor(msg.hwnd, GA_ROOT);
        let Some(s) = OPEN.with_borrow(|all| all.get(&(h as isize)).cloned()) else { return false };
        let k = msg.wParam as u32;
        let ctrl = GetKeyState(0x11) < 0;
        let back = GetKeyState(0x10) < 0;
        match (msg.message, k) {
            (WM_KEYDOWN, 27) => s.run(h, Action::Cancel),
            (WM_KEYDOWN, 9) if !ctrl => {
                let a = s.actions();
                let at = a.iter().position(|&v| Some(v) == s.key.get()).unwrap_or(a.len()-1);
                let next = a[(at + if back { a.len()-1 } else { 1 }) % a.len()];
                s.key.set(Some(next));
                if next == Action::Name { s.run(h, next); } else { SetFocus(h); }
                InvalidateRect(h, ptr::null(), 0);
            }
            (WM_KEYDOWN, 9 | 37 | 39) if ctrl && (k == 9 || msg.hwnd != s.edit) || msg.hwnd == h && matches!(s.key.get(), None | Some(Action::Page(_))) => {
                let pages = s.tabs();
                let i = pages.iter().position(|&v| v == s.tab.get()).unwrap_or(0);
                let n = pages[(i + if k == 37 || k == 9 && back { pages.len()-1 } else { 1 }) % pages.len()];
                SetFocus(h);
                s.key.set(Some(Action::Page(n)));
                s.run(h, Action::Page(n));
            }
            (WM_KEYDOWN, 13) if msg.lParam & (1 << 30) == 0 => s.run(h, s.key.get().filter(|_| msg.hwnd == h).unwrap_or(Action::Ok)) ,
            (WM_KEYDOWN, 32) if msg.hwnd == h => if let Some(a) = s.key.get() { s.run(h,a); },
            (WM_KEYDOWN, 0x74) => s.run(h, Action::Refresh),
            (WM_KEYDOWN, 0x43) if ctrl && msg.hwnd == h => s.run(h, Action::Copy),
            (WM_KEYDOWN, 0x41) if ctrl && msg.hwnd == s.edit => { SendMessageW(s.edit, EM_SETSEL, 0, -1); }
            _ => {
                TranslateMessage(msg);
                DispatchMessageW(msg);
            }
        }
        true
    }
}
