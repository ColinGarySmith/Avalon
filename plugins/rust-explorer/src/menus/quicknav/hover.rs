#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE, GetCapture};

const TIMER: usize = 0x6175;
type Hit = (usize,usize);
thread_local! {
    static ARMED: Cell<Option<(HWND, Hit, i32, i32)>> = const { Cell::new(None) };
}

fn delay(ms: u32, crossing: bool) -> u32 {
    if crossing { ms.max(450) } else { ms }
}

pub(super) unsafe fn cancel(w: HWND) {
    if ARMED.get().is_some_and(|a| a.0 == w) {
        KillTimer(w,TIMER);
        ARMED.set(None);
    }
}

// A row is only intentional once the pointer settles. Give an existing branch
// extra protection when travelling diagonally into its child, even at 150 ms.
unsafe fn arm(w: HWND, p: POINT, at: Option<Hit>, crossing: bool) {
    let ms = ui::preferences::hover_ms();
    let Some(item) = at else { cancel(w); return };
    if ms == 0 || !GetCapture().is_null() { cancel(w); return; }
    if let Some((old,key,x,y)) = ARMED.get() {
        if old == w && key == item && (x-p.x).abs() <= 2 && (y-p.y).abs() <= 2 { return; }
        cancel(old);
    }
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags:TME_LEAVE, hwndTrack:w, dwHoverTime:0 };
    TrackMouseEvent(&mut track);
    if SetTimer(w,TIMER,delay(ms,crossing),None) != 0 { ARMED.set(Some((w,item,p.x,p.y))); }
}

unsafe fn settled(w: HWND) -> Option<(Hit,POINT)> {
    let (old,item,x,y) = ARMED.get()?;
    if old != w { return None; }
    cancel(w);
    let mut pt = POINT::default();
    if GetCursorPos(&mut pt)==0 || WindowFromPoint(pt)!=w || GetForegroundWindow()!=GetAncestor(w,GA_ROOT)
        || !GetCapture().is_null() || ui::preferences::hover_ms()==0 { return None; }
    ScreenToClient(w,&mut pt);
    ((pt.x-x).abs()<=2 && (pt.y-y).abs()<=2).then_some((item,pt))
}

pub(super) unsafe fn root_item(w: HWND, pt: POINT) -> Option<Hit> {
    let mut hit = LVHITTESTINFO { pt, ..std::mem::zeroed() };
    let i = usize::try_from(SendMessageW(w,LVM_HITTEST,0,&mut hit as *mut _ as isize)).ok()?;
    ST.with(|state| {
        let st = state.try_borrow().ok()?;
        (st.list == w && !st.rows.get(i)?.hdr).then_some((0,i))
    })
}

pub(crate) unsafe fn root(w: HWND,msg:u32,wp:usize,lp:isize) -> bool {
    if desk() { return false; }
    match msg {
        WM_MOUSEMOVE if wp & 0x1f == 0 && ui::preferences::hover_ms()!=0 => {
            let pt = POINT { x: lp as i16 as i32, y:(lp>>16) as i16 as i32 };
            let child = GetDlgItem(w,ID);
            let mut rect = RECT::default();
            GetClientRect(w,&mut rect);
            let item = root_item(w,pt).filter(|_| pt.x < origin(rect.right,ui::sc(239),ui::sc(99)));
            arm(w,pt,item,!child.is_null());
        }
        WM_TIMER if wp==TIMER => {
            if let Some((key,pt)) = settled(w) {
                if root_item(w,pt)==Some(key) {
                    let child = GetDlgItem(w,ID);
                    let mut data = 0;
                    if !child.is_null() && windows_sys::Win32::UI::Shell::GetWindowSubclass(child,Some(proc),1,&mut data)!=0 {
                        let nav = &*(data as *const Nav);
                        if ST.with_borrow(|st| st.rows.get(key.1).is_some_and(|row| nav.cols[0].path == st.dir.join(&row.name))) { return true; }
                    }
                    let owner = GetParent(w);
                    create(owner,w,key.1,false);
                }
            }
            return true;
        }
        ui::WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL | WM_KEYDOWN |
        WM_SHOWWINDOW | WM_SIZE | LVM_SETITEMCOUNT | WM_NCDESTROY | WM_VSCROLL => cancel(w),
        _ => {}
    }
    false
}

pub(super) unsafe fn panel(w:HWND,msg:u32,wp:usize,lp:isize,s:&mut Nav,r:RECT) -> bool {
    match msg {
        WM_MOUSEMOVE if wp & 0x1f == 0 && ui::preferences::hover_ms()!=0 => {
            let pt = POINT { x: lp as i16 as i32, y:(lp>>16) as i16 as i32 };
            let at = s.hit(r,pt.x,pt.y).filter(|&(c,row)| row>0 && matches!(s.cols[c].body, Body::Folder(_))
                && !(c+1<s.cols.len() && s.cols[c].selected==Some(row-1)));
            arm(w,pt,at,at.is_some_and(|(c,_)| c+1<s.cols.len()));
        }
        WM_TIMER if wp==TIMER => {
            if let Some(((c,row),pt)) = settled(w) {
                if s.hit(r,pt.x,pt.y)==Some((c,row)) && matches!(s.cols[c].body,Body::Folder(_)) {
                    choose(w,s,c,row);
                    s.publish();
                    InvalidateRect(w,null(),0);
                }
            }
            return true;
        }
        ui::WM_MOUSELEAVE => { cancel(w); s.hot=None; InvalidateRect(w,null(),0); }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL | WM_KEYDOWN | WM_SIZE => cancel(w),
        _ => {}
    }
    false
}

#[test]
fn crossing_protects_short_delays_and_respects_longer_ones() {
    assert_eq!(delay(150,false),150);
    assert_eq!(delay(150,true),450);
    assert_eq!(delay(1000,true),1000);
}


