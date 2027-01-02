//! A cascade rooted in the active list. Navigation is provisional until a heading is opened.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{cell::Cell, ffi::OsString, ptr::null, sync::{Arc, atomic::AtomicBool, mpsc}};
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::{SetFocus, GetFocus}, Shell::{SetWindowSubclass, RemoveWindowSubclass, DefSubclassProc}}};

mod actions;
mod draw;
mod history;
pub(crate) mod transfer;
pub(crate) mod trail;
pub(crate) mod hold;
mod width;
mod folder;
mod icons;
mod scroll;
pub(crate) mod play;
pub(crate) mod hover;

pub(crate) const ID: i32 = 0x6174;
const READY: u32 = WM_APP + 0x682;
const FOCUS: u32 = WM_APP + 0x683;
pub(crate) use hold::{enabled,init,set};

struct Entry { name: OsString, folder: bool, icon: icons::Icon }

enum Body {
    Waiting,
    Notice(String),
    Folder(Vec<Entry>),
    Actions(Vec<Command>, actions::Context),
}

struct Column {
    reload: Option<folder::Read>,
    path: PathBuf,
    body: Body,
    selected: Option<usize>,
    top: usize,
}
impl Column {
    fn count(&self) -> usize {
        match &self.body {
            Body::Folder(items) => items.len(),
            Body::Actions(rows, _) => rows.len(),
            _ => 0,
        }
    }
    fn reveal(&mut self, index: usize, page: usize) {
        self.selected = Some(index);
        self.top = self.top.min(index).max((index+1).saturating_sub(page));
    }
}

struct Nav {
    resume: Option<PathBuf>,
    keys: trail::Keys,
    files: icons::Files,
    owner: HWND,
    list: HWND,
    root: PathBuf,
    cols: Vec<Column>,
    sizing: width::Sizing,
    scrolling: Option<scroll::Drag>,
    pitch: i32,
    hot: Option<(usize,usize)>,
    changes: transfer::Changes,
    press: Option<POINT>,
    down: Option<(usize,usize)>,
    pending: Option<folder::Read>,
}

pub(crate) unsafe fn start(owner: HWND, list: HWND, i: usize) -> bool {
    if hold::clicked(owner,list,i) || trail::repeated(list,i) { return true; }
    create(owner,list,i,true)
}
use history::create;

pub(crate) use width::resize;
use width::root_edge;

pub(crate) use transfer::wheel;
pub(crate) use history::{branch_target, reopen};

// Dispatch only after releasing the panel state. Menu tracking and focus changes can destroy this child.
enum Go { Return, Root(PathBuf), Folder(PathBuf), Command(PathBuf,u32,actions::Context,POINT) }

unsafe fn choose(w: HWND, s: &mut Nav, c: usize, row: usize) -> Option<Go> {
    let left = s.bounds(w,c).left;
    s.keys.reset();
    let col = s.cols.get_mut(c)?;
    if row == 0 {
        return if matches!(col.body, Body::Actions(..)) {
            s.cols.truncate(c+1);
            s.back();
            s.cols.is_empty().then_some(Go::Return)
        } else { Some(Go::Folder(col.path.clone())) };
    }
    let index = row-1;
    match &mut col.body {
        Body::Folder(items) => {
            let item = items.get(index)?;
            let (path,dir) = (col.path.join(&item.name),item.folder);
            col.selected = Some(index);
            s.cols.truncate(c+1);
            s.append(w,path,dir);
            None
        }
        Body::Actions(rows,entries) => {
            let id = rows.get(index)?.id;
            if actions::branch(id) {
                let child = entries.expand(id);
                let path = col.path.clone();
                col.selected = Some(index);
                s.cols.truncate(c+1);
                s.cols.push(Column {reload:None,path,body:child,selected:None,top:0});
                s.hot = None;
                return None;
            }
            let mut pt = POINT { x: left, y: (row-col.top) as i32*s.pitch };
            ClientToScreen(w,&mut pt);
            Some(Go::Command(col.path.clone(),id,if id==MENU_OPEN { Default::default() } else { std::mem::take(entries) },pt))
        }
        _ => None,
    }
}

use trail::perform;

thread_local! {
    static CONTEXT_MENU: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: usize, lp: isize, _: usize, data: usize) -> isize {
    let raw = data as *mut Nav;
    match msg {
        WM_DESTROY => { transfer::revoke(w); }
        WM_NCDESTROY => {
            play::panel(w,msg,wp,lp,&mut *raw,RECT::default());
            trail::clear((*raw).list);
            hold::cancel(w);
            (*raw).sizing.clear(w);
            RemoveWindowSubclass(w, Some(proc), 1);
            drop(Box::from_raw(raw));
            return DefSubclassProc(w,msg,wp,lp);
        }
        width::RESIZE_ROOT => { resize(w); return 0; }
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_KILLFOCUS => {
            hover::cancel(w);
            hold::cancel(w);
            // Retain a branch when moving focus between the two browsers.
            let next = wp as HWND;
            let same_browser = !next.is_null() && panes::root(next)==(*raw).owner;
            let editing_address = ST.with_borrow(|s| s.edit == next);
            if same_browser && !editing_address && CONTEXT_MENU.get() != w && !panes::enabled() && !panes::parked() {
                DestroyWindow(w);
            }
            return 0;
        }
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as isize,
        WM_ERASEBKGND => return 1,
        FOCUS => {
            if GetFocus() == (*raw).list { SetFocus(w); }
            return 0;
        }
        _ => {}
    }
    if matches!(msg,WM_LBUTTONDOWN|WM_LBUTTONDBLCLK) && GetFocus() != w { SetFocus(w); }
    let state = &mut *raw;
    let mut r = RECT::default();
    GetClientRect(w,&mut r);
    let hit = |nav:&Nav| nav.hit(r, lp as i16 as i32, (lp>>16) as i16 as i32);
    if play::panel(w,msg,wp,lp,state,r) { return 0; }
    if scroll::handle(w,msg,lp,state,r) { return 0; }
    if transfer::mouse(w,msg,wp,lp,state) { return 0; }
    if width::handle(w,msg,wp,lp,state,r) { return 0; }
    if hold::panel(w,msg,wp,lp,state,r) { return 0; }
    if hover::panel(w,msg,wp,lp,state,r) { return 0; }
    let mut action = None;
    match msg {
        WM_PAINT => { state.paint(w,r); return 0; }
        WM_RBUTTONUP => {
            let Some((column, row)) = hit(state) else { return 0; };
            let col = &state.cols[column];
            let Body::Folder(entries) = &col.body else { return 0; };
            let Some(entry) = row.checked_sub(1).and_then(|i| entries.get(i)) else { return 0; };
            let dir = col.path.clone();
            let item = dir.join(&entry.name);
            let owner = state.owner;
            let mut at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ClientToScreen(w, &mut at);
            // Menu tracking pumps messages. Keep only owned paths and handles across it.
            let prior = CONTEXT_MENU.replace(w);
            item_menu(owner, &dir, &[item], Some(at));
            CONTEXT_MENU.set(prior);
            return 0;
        }
        transfer::CHANGED => transfer::refresh(state,r),
        sh::cascade::UPDATE => { actions::receive(state); }
        icons::DONE => {}
        READY => {
            folder::apply_updates(state,r);
            if let Some(load) = &state.pending {
                if let Ok(body) = load.rx.try_recv() {
                    if let Some(last) = state.cols.last_mut() { last.body = body; }
                    state.pending = None;
                    history::advance(w,state,r);
                }
            }
        }
        WM_MOUSEMOVE => {
            let at = hit(state);
            if state.hot == at { return 0; }
            state.hot = at;
        }
        WM_CHAR => { state.type_name(w,r,wp); }
        WM_KEYDOWN if wp == 72 && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17)<0 => {
            PostMessageW(state.owner,crate::wm::WM_UI,31,0);
            return 0;
        }
        WM_KEYDOWN if wp == 87 && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17)<0 => {
            PostMessageW(state.owner,crate::wm::WM_UI,2,ST.with_borrow(|s| s.active) as isize);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            state.down = hit(state);
            transfer::arm(w,state,lp);
            return 0;
        }
        WM_LBUTTONUP => {
            if let Some((c,row)) = state.down.take().filter(|p| Some(*p)==hit(state)) {
                if row == 0 && (lp as i16 as i32) < state.bounds(w,c).left + ui::sc(24) {
                    state.cols.truncate(c+1);
                    state.back();
                    if state.cols.is_empty() { action = Some(Go::Return); }
                } else {
                    action = state.click(w,c,row,lp);
                }
            }
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT { x: lp as i16 as i32, y: (lp>>16) as i16 as i32 };
            ScreenToClient(w,&mut p);
            let c = state.column(r,p.x);
            let page = state.page(r);
            let col = &mut state.cols[c];
            let delta = (wp>>16) as i16 as i32;
            col.top = col.top.saturating_add_signed((-delta.signum()*3) as isize).min(col.count().saturating_sub(page));
            state.hot = None;
        }
        WM_KEYDOWN => {
            if wp == 84 && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17)<0 {
                PostMessageW(state.owner,crate::wm::WM_UI,3,0);
                return 0;
            }
            let c = state.cols.len()-1;
            let page = state.page(r);
            let col = &mut state.cols[c];
            let n = col.count();
            match wp {
                27 => action = Some(Go::Return),
                8 | 37 => { state.back(); if state.cols.is_empty() { action = Some(Go::Return); } }
                13 | 39 if n > 0 => {
                    let i = col.selected.unwrap_or(col.top);
                    action = choose(w,state,c,i+1);
                }
                38 | 40 | 36 | 35 if n > 0 => {
                    let i = match wp {
                        36 => 0, 35 => n-1,
                        38 => col.selected.map_or(n-1,|i| i.saturating_sub(1)),
                        _ => col.selected.map_or(col.top,|i| (i+1).min(n-1)),
                    };
                    col.reveal(i,page);
                    state.hot = None;
                }
                _ => return 0,
            }
        }
        WM_SIZE => {
            let page = state.page(r);
            for col in &mut state.cols { col.top = col.top.min(col.count().saturating_sub(page)); }
        }
        _ => return DefSubclassProc(w,msg,wp,lp),
    }
    // Launching a file leaves the cascade and its command session intact.
    if let Some(Go::Command(file,MENU_OPEN,_,_)) = action {
        let owner = state.owner;
        InvalidateRect(w,null(),0);
        activate(owner,file,false);
        return 0;
    }
    if let Some(a) = action { perform(w,state.owner,state.list,state.root.clone(),a); }
    else { state.publish(); InvalidateRect(w,null(),0); }
    0
}
