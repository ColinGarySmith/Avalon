#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

struct Scrollbar {
    track: RECT,
    thumb: RECT,
    max_top: usize,
}

impl Scrollbar {
    fn new(track: RECT, count: usize, page: usize, top: usize, minimum: i32) -> Option<Self> {
        let max_top = count.saturating_sub(page);
        let height = track.bottom-track.top;
        if max_top==0 || height<2 || track.right<=track.left { return None; }
        let thumb_height = ((height as u64 * page as u64 / count as u64) as i32).clamp(minimum.min(height-1), height-1);
        let offset = (u64::from((height-thumb_height) as u32) * top.min(max_top) as u64 / max_top as u64) as i32;
        let thumb = RECT { top: track.top+offset, bottom: track.top+offset+thumb_height, ..track };
        Some(Self {track,thumb,max_top})
    }

    fn top_at(&self, y: i32) -> usize {
        let travel = self.track.bottom-self.track.top-(self.thumb.bottom-self.thumb.top);
        let offset = (y-self.track.top).clamp(0,travel) as u64;
        ((offset*self.max_top as u64+travel as u64/2)/travel as u64) as usize
    }
}

pub(super) struct Drag { column: usize, mouse_y: i32, thumb_y: i32, top: usize }

impl Nav {
    fn scrollbar(&self,r:RECT,c:usize) -> Option<Scrollbar> {
        let pane = self.rect(r,c);
        let col = self.cols.get(c)?;
        // Keep the divider's horizontal resize area along the outer edge.
        let right = pane.right-ui::sc(4);
        let track = RECT { left:right-ui::sc(12),right,top:self.pitch,bottom:pane.bottom };
        Scrollbar::new(track,col.count(),self.page(r),col.top,ui::sc(18))
    }

    pub(super) fn row_edge(&self,r:RECT,c:usize) -> i32 {
        self.scrollbar(r,c).map_or_else(|| self.rect(r,c).right-1, |bar| bar.track.left)
    }

    pub(super) unsafe fn paint_scroll(&self,dc:HDC,r:RECT,c:usize) {
        let Some(bar) = self.scrollbar(r,c) else { return };
        let p = ui::pal();
        let track = ui::look::roles().status;
        let color = if self.scrolling.as_ref().is_some_and(|drag| drag.column==c) { p.accent }
            else { winrust_common::style::mix(track,p.text,0.54) };
        ui::fill(dc,bar.track,track,0);
        let inset = ui::sc(2);
        let thumb = RECT { left:bar.thumb.left+inset,right:bar.thumb.right-inset,..bar.thumb };
        ui::fill(dc,thumb,color,0);
    }

    unsafe fn repaint_column(&self,w:HWND,r:RECT,c:usize) {
        if c>=self.layout(r.right).0 && c<self.cols.len() {
            let area = self.rect(r,c);
            InvalidateRect(w,&area,0);
        }
    }
}

pub(super) unsafe fn handle(w:HWND,msg:u32,lp:isize,s:&mut Nav,r:RECT) -> bool {
    let y = (lp>>16) as i16 as i32;
    if let Some(drag) = &s.scrolling {
        let c = drag.column;
        return match msg {
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                if let Some(bar) = s.scrollbar(r,c) {
                    s.cols[c].top = if y==drag.mouse_y { drag.top.min(bar.max_top) }
                        else { bar.top_at(drag.thumb_y+y-drag.mouse_y) };
                }
                if msg==WM_LBUTTONUP {
                    s.scrolling = None;
                    ReleaseCapture();
                }
                s.repaint_column(w,r,c);
                true
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                s.scrolling = None;
                if msg==WM_CANCELMODE { ReleaseCapture(); }
                s.repaint_column(w,r,c);
                true
            }
            WM_MOUSEWHEEL => true,
            _ => false,
        };
    }
    if !matches!(msg,WM_LBUTTONDOWN|WM_LBUTTONDBLCLK) { return false; }
    let x = lp as i16 as i32;
    let c = s.column(r,x);
    let Some(bar) = s.scrollbar(r,c).filter(|bar| ui::inside(&bar.track,x,y)) else { return false; };
    hover::cancel(w);
    hold::cancel(w);
    s.sizing.clear(w);
    s.down = None;
    if let Some((previous,_)) = s.hot.take() { s.repaint_column(w,r,previous); }
    let page = s.page(r);
    let col = &mut s.cols[c];
    if ui::inside(&bar.thumb,x,y) {
        s.scrolling = Some(Drag { column:c,mouse_y:y,thumb_y:bar.thumb.top,top:col.top });
        SetCapture(w);
    } else if y<bar.thumb.top {
        col.top = col.top.saturating_sub(page);
    } else {
        col.top = col.top.saturating_add(page).min(bar.max_top);
    }
    s.repaint_column(w,r,c);
    true
}

#[test]
fn scroll_thumb_is_proportional_and_reaches_both_ends() {
    let track = ui::rc(90,20,100,220);
    assert!(Scrollbar::new(track,10,10,0,18).is_none());
    let first = Scrollbar::new(track,100,10,0,18).unwrap();
    assert_eq!((first.thumb.top,first.thumb.bottom),(20,40));
    assert_eq!((first.top_at(-1),first.top_at(110),first.top_at(500)),(0,45,90));
    let last = Scrollbar::new(track,15_000,10,usize::MAX,18).unwrap();
    assert_eq!((last.thumb.top,last.thumb.bottom),(202,220));
    assert_eq!(last.top_at(last.thumb.top),14_990);
}
