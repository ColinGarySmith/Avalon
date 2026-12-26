//! Store one DPI-independent preference. Compression only affects the current layout.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetCapture, ReleaseCapture, TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE};

pub(crate) unsafe fn resize(w: HWND) {
    let mut r = RECT::default();
    GetClientRect(GetParent(w), &mut r);
    if r.right == 0 || r.bottom == 0 { return; }
    let left = origin(r.right, ui::sc(239), ui::sc(99));
    SetWindowPos(w, HWND_TOP, left, 0, r.right-left, r.bottom, SWP_NOACTIVATE);
}

// Keep the real folder list on the left so Ctrl/Shift, dragging and its scroll anchor stay native.
pub(super) fn origin(w: i32, preferred: i32, min: i32) -> i32 { preferred.min((w/3).max(min)).min(w/2) }

struct Drag { start: i32, original: i32, displayed: i32 }

impl Drag {
    fn width(&self, x: i32, scale: f32) -> i32 {
        if x == self.start { return self.original; }
        ((self.displayed + x-self.start) as f32 / scale).round().clamp(128.,800.) as i32
    }
}

pub(super) struct Sizing {
    pub width: i32,
    drag: Option<Drag>,
    hint: Option<(usize,usize)>,
}

impl Sizing {
    pub fn new() -> Self { Self { width: ui::preferences::nav_width(), drag: None, hint: None } }

    pub unsafe fn clear(&mut self,w:HWND) {
        if self.hint.take().is_some() { ui::hide_tip(w); }
    }
}

impl Nav {
    fn divider(&self,r:RECT,x:i32) -> Option<i32> {
        let first = self.layout(r.right).0;
        (first..self.cols.len()).map(|c| self.rect(r,c))
            .find(|pane| (pane.right-x).abs() <= ui::sc(4))
            .map(|pane| pane.right-pane.left)
    }

    unsafe fn show_name(&self,w:HWND,r:RECT,c:usize,row:usize) {
        let Some(col) = self.cols.get(c) else { return };
        let mut area = self.rect(r,c);
        let (name,space) = if row == 0 {
            (col.path.file_name().unwrap_or(col.path.as_os_str()),ui::sc(24)+ui::sc(21))
        } else {
            area.top = (row-col.top) as i32*self.pitch;
            if let Body::Actions(rows,_) = &col.body {
                let Some(cmd) = rows.get(row-1) else { return };
                let arrow = actions::branch(cmd.id);
                (std::ffi::OsStr::new(&cmd.label),2+ui::sc(24)+ui::sc(if arrow {16} else {5}))
            } else {
                let Body::Folder(rows) = &col.body else { return };
                let Some(entry) = rows.get(row-1) else { return };
                (entry.name.as_os_str(),2+ui::sc(24)+ui::sc(if entry.folder {16} else {5}))
            }
        };
        area.bottom = (area.top+self.pitch).min(r.bottom);
        let label = name.to_string_lossy();
        let dc = GetDC(w);
        let font = ui::font(12,400,ui::ui_face());
        let old = SelectObject(dc,font as _);
        let mut size = RECT::default();
        DrawTextW(dc,crate::w(&label).as_ptr(),-1,&mut size,DT_CALCRECT|DT_SINGLELINE|DT_NOPREFIX);
        SelectObject(dc,old);
        DeleteObject(font as _);
        ReleaseDC(w,dc);
        if size.right > area.right-area.left-space { ui::show_label_tip(w,area,&label); }
    }
}

unsafe fn cursor() { SetCursor(LoadCursorW(std::ptr::null_mut(),IDC_SIZEWE)); }

pub(super) unsafe fn handle(w:HWND,msg:u32,wp:usize,lp:isize,s:&mut Nav,r:RECT) -> bool {
    let x = lp as i16 as i32;
    let y = (lp>>16) as i16 as i32;
    if let Some(drag) = &s.sizing.drag {
        match msg {
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                s.sizing.width = drag.width(x,ui::scale());
                InvalidateRect(w,null(),0);
                if msg==WM_LBUTTONUP {
                    let changed = s.sizing.width != drag.original;
                    s.sizing.drag = None;
                    if changed { ui::preferences::save_nav_width(s.sizing.width); }
                    ReleaseCapture();
                }
                return true;
            }
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_KEYDOWN => {
                s.sizing.width = drag.original;
                s.sizing.drag = None;
                InvalidateRect(w,null(),0);
                if msg!=WM_CAPTURECHANGED { ReleaseCapture(); }
                return true;
            }
            WM_SETCURSOR => { cursor(); return true; }
            WM_MOUSEWHEEL => return true,
            _ => {}
        }
    }
    match msg {
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(w,&mut pt);
            if s.divider(r,pt.x).is_some() { cursor(); return true; }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN => {
            if let Some(displayed) = s.divider(r,x) {
                hover::cancel(w);
                s.sizing.clear(w);
                s.down = None;
                cursor();
                if msg==WM_LBUTTONDOWN {
                    s.sizing.drag = Some(Drag {start:x,original:s.sizing.width,displayed});
                    SetCapture(w);
                }
                return true;
            }
            let at = s.hit(r,x,y);
            if msg==WM_LBUTTONDOWN || at!=s.sizing.hint {
                s.sizing.clear(w);
                if msg==WM_MOUSEMOVE && wp==0 && at.is_some() {
                    s.sizing.hint = at;
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags:TME_LEAVE, hwndTrack:w, dwHoverTime:0 };
                    TrackMouseEvent(&mut track);
                    SetTimer(w,ui::TIP_TIMER,ui::TIP_DELAY,None);
                }
            }
        }
        WM_TIMER if wp==ui::TIP_TIMER => {
            KillTimer(w,ui::TIP_TIMER);
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            if WindowFromPoint(pt)==w {
                ScreenToClient(w,&mut pt);
                if let Some((c,row)) = s.sizing.hint.filter(|&at| s.hit(r,pt.x,pt.y)==Some(at)) {
                    s.show_name(w,r,c,row);
                }
            }
            return true;
        }
        ui::WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_KEYDOWN | WM_SIZE | WM_RBUTTONDOWN => s.sizing.clear(w),
        _ => {}
    }
    false
}

#[test]
fn drag_uses_displayed_pixels_but_saves_logical_width() {
    let d = Drag {start:300, original:320, displayed:240};
    assert_eq!(d.width(300,1.5),320);
    assert_eq!(d.width(420,1.5),240);
    assert_eq!(d.width(0,1.),128);
    assert_eq!(d.width(1500,1.),800);
}
