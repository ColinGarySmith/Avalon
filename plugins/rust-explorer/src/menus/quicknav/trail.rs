//! Preview a path in the chrome without changing the native list or its history.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use std::{cell::RefCell, time::{Duration,Instant}};

thread_local! {
    static REPEAT: Cell<Option<(HWND,usize)>> = const { Cell::new(None) };
    static PREVIEW: RefCell<Option<(HWND,PathBuf)>> = const { RefCell::new(None) };
}

pub(crate) fn preview() -> Option<PathBuf> {
    PREVIEW.with_borrow(|p| p.as_ref().map(|(_,path)| path.clone()))
}

fn chrome() {
    if let Some(tab) = ST.with(|s| s.try_borrow().ok().map(|s| s.tab)) {
        if !tab.is_null() { unsafe { InvalidateRect(tab,null(),0); } }
    }
}

pub(super) fn clear(list:HWND) {
    if PREVIEW.with_borrow(|p| p.as_ref().is_some_and(|p| p.0==list)) {
        PREVIEW.set(None);
        chrome();
    }
}

fn start_overlay() -> Option<HWND> {
    if !enabled() { return None; }
    let (list, dir) = ST.with_borrow(|s| (s.list, s.dir.clone()));
    let overlay = unsafe { GetDlgItem(list, ID) };
    if overlay.is_null() || Some(dir) != winrust_common::avalon_start::folder() { return None; }
    Some(overlay)
}

pub(crate) fn can_back_in_start() -> bool { start_overlay().is_some() }

pub(crate) fn back_in_start() -> bool {
    let Some(overlay) = start_overlay() else { return false; };
    unsafe { SendMessageW(overlay, WM_KEYDOWN, 8, 0); }
    true
}

pub(crate) unsafe fn close_overlay() {
    let list=ST.with_borrow(|s|s.list);
    if !list.is_null() { hold::dismiss(list); }
}

pub(crate) fn new_tab(owner: HWND) {
    let folder = preview();
    let list = ST.with_borrow(|s| s.list);
    if !list.is_null() { unsafe { hold::dismiss(list); } }
    tab_new();
    if let Some(dir) = folder.filter(|d| *d!=cur_dir()) { load(owner,dir); }
    unsafe { SetFocus(list); }
    chrome();
}

#[derive(Default)]
pub(super) struct Keys {
    prefix: String,
    since: Option<Instant>,
    last: Option<(PathBuf,Instant,i32,i32)>,
}

impl Keys {
    pub fn reset(&mut self) { self.prefix.clear(); self.since=None; }
}

impl Nav {
    pub(super) fn publish(&self) {
        let dir = self.cols.iter().rev().find(|col| !matches!(col.body,Body::Actions(..)))
            .map_or(&self.root,|col| &col.path);
        if PREVIEW.with_borrow(|p| p.as_ref().is_some_and(|p| p.0==self.list && p.1==*dir)) { return; }
        PREVIEW.set(Some((self.list,dir.clone())));
        chrome();
    }

    pub(super) unsafe fn click(&mut self,w:HWND,c:usize,row:usize,lp:isize) -> Option<Go> {
        let col = self.cols.get(c)?;
        if let Body::Folder(items) = &col.body {
            if let Some(i) = row.checked_sub(1) {
                let item = items.get(i)?;
                let path = col.path.join(&item.name);
                let (x,y) = (lp as i16 as i32,(lp>>16) as i16 as i32);
                if item.folder && self.keys.last.take().is_some_and(|(old,time,a,b)|
                    old==path && time.elapsed().as_millis() <= GetDoubleClickTime() as u128
                        && (x-a).abs()<=GetSystemMetrics(SM_CXDOUBLECLK)/2 && (y-b).abs()<=GetSystemMetrics(SM_CYDOUBLECLK)/2) {
                    return Some(Go::Root(path));
                }
                if item.folder { self.keys.last=Some((path.clone(),Instant::now(),x,y)); }
                if self.cols.get(c+1).is_some_and(|next| next.path==path) {
                    self.cols.truncate(c+1);
                    self.cols[c].selected=None;
                    self.pending=None;
                    self.hot=None;
                    return None;
                }
            }
        }
        choose(w,self,c,row)
    }

    pub(super) unsafe fn type_name(&mut self,w:HWND,r:RECT,wp:usize) {
        let Some(ch)=char::from_u32(wp as u32).filter(|ch| !ch.is_control()) else { return };
        let Some(c)=self.hot.map(|p| p.0).filter(|&c| matches!(self.cols[c].body,Body::Folder(_)))
            .or_else(||self.cols.iter().rposition(|col| matches!(col.body,Body::Folder(_)))) else { return };
        let page=self.page(r);
        let col=&mut self.cols[c];
        let Body::Folder(items)=&col.body else { return };
        let fresh=self.keys.since.is_none_or(|time| time.elapsed()>Duration::from_millis(1000));
        if fresh { self.keys.prefix.clear(); }
        self.keys.since=Some(Instant::now());
        let letter=ch.to_lowercase().to_string();
        let repeat=self.keys.prefix==letter;
        if !repeat { self.keys.prefix.push_str(&letter); }
        let start=if fresh || repeat { col.selected.map_or(0,|i|i+1) } else { col.selected.unwrap_or(0) };
        let Some(index)=prefix(items,&self.keys.prefix,start) else { return };
        col.reveal(index,page);
        self.cols.truncate(c+1);
        self.pending=None;
        self.hot=None;
        hover::cancel(w);
    }
}

fn prefix(items:&[Entry],key:&str,start:usize) -> Option<usize> {
    (0..items.len()).map(|i|(i+start)%items.len()).find(|&i| {
        let name=items[i].name.to_string_lossy();
        if name.is_ascii() && key.is_ascii() {
            name.get(..key.len()).is_some_and(|s|s.eq_ignore_ascii_case(key))
        } else { name.to_lowercase().starts_with(key) }
    })
}

pub(super) fn repeated(list:HWND,i:usize) -> bool { REPEAT.take()==Some((list,i)) }

pub(crate) unsafe fn root(list:HWND,msg:u32,wp:usize,lp:isize) -> bool {
    if play::root(list,msg,wp,lp) { return true; }
    // The native list destroys its child on mouse-down, before NM_CLICK.
    // Snapshot the branch first so the same click can close it.
    if msg==WM_LBUTTONDOWN {
        REPEAT.set(None);
        let overlay=GetDlgItem(list,ID);
        if !overlay.is_null() && wp & 0x1f==1 {
            let pt=POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32};
            if let Some((_,i))=hover::root_item(list,pt) {
                let mut data=0;
                if windows_sys::Win32::UI::Shell::GetWindowSubclass(overlay,Some(proc),1,&mut data)!=0 {
                    let nav=&*(data as *const Nav);
                    if ST.with(|s|s.try_borrow().ok().is_some_and(|s|s.rows.get(i).is_some_and(|r| nav.cols[0].path==s.dir.join(&r.name)))) {
                        REPEAT.set(Some((list,i)));
                    }
                }
            }
        }
    } else if matches!(msg,WM_NCDESTROY | WM_CANCELMODE | LVM_SETITEMCOUNT | WM_KEYDOWN) {
        REPEAT.set(None);
    }
    if msg==WM_LBUTTONDBLCLK && wp & 0x1f==1 && !desk() {
        let pt=POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32};
        if let Some((_,i))=hover::root_item(list,pt) {
            if let Some(path)=hold::folder_at(list,i) {
                hold::dismiss(list);
                hold::details(GetParent(list),path);
                return true;
            }
        }
    }
    if msg==WM_CHAR && wp>=32 {
        let panel=GetDlgItem(list,ID);
        if !panel.is_null() {
            hover::cancel(list);
            SetFocus(panel);
            PostMessageW(panel,msg,wp,lp);
            return true;
        }
    }
    false
}

#[test]
fn prefix_search_wraps_and_matches_unicode() {
    let rows=["AppData","Apple","Été"].map(|name| Entry{name:name.into(),folder:true,icon:Default::default()});
    assert_eq!(prefix(&rows,"app",1),Some(1));
    assert_eq!(prefix(&rows,"appd",2),Some(0));
    assert_eq!(prefix(&rows,"été",0),Some(2));
    assert_eq!(prefix(&[],"a",0),None);
}

pub(super) unsafe fn perform(w: HWND, h: HWND, list: HWND, root: PathBuf, action: Go) {
    SetFocus(list);
    if IsWindow(w) != 0 { DestroyWindow(w); }
    if !ST.with_borrow(|st| st.dir == root && st.list == list) { return; }
    match action {
        Go::Return => {}
        Go::Folder(dir) => hold::details(h,dir),
        Go::Root(dir) => hold::details(h,dir),
        Go::Command(file,id,entries,at) => {
            let Some(dir) = file.parent() else { return };
            entries.execute(h,dir,&file,id,at);
        }
    }
}


impl Nav {
    pub(super) fn append(&mut self, w: HWND, path: PathBuf, dir: bool) {
        self.keys.reset();
        self.pending = None;
        self.hot = None;
        self.down = None;
        self.resume=None;
        let archive = if dir { None } else { zipx::split_zip(&path) };
        let body = if dir || archive.as_ref().is_some_and(|(_,inner)| inner.is_empty()) {
            match folder::scan(w as usize, path.clone()) {
                Ok(read) => { self.pending = Some(read); Body::Waiting }
                Err(err) => Body::Notice(err.to_string()),
            }
        } else {
            if archive.is_some() {
                Body::Actions(vec![Command { id:MENU_OPEN, label:open_label().into(), glyph:"", divider:false }], Default::default())
            } else { actions::build(w,&path,&self.root) }
        };
        self.cols.push(Column { reload: None, path, body, selected: None, top: 0 });
    }
    pub(super) fn back(&mut self) {
        self.pending = None;
        self.keys.reset();
        self.resume=None;
        self.cols.pop();
        if let Some(last) = self.cols.last_mut() { last.selected=None; }
        self.hot = None;
        self.down = None;
    }
}

