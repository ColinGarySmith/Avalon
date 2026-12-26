use super::*;

pub(crate) unsafe fn wheel(msg: &MSG) -> bool {
    let target = WindowFromPoint(msg.pt);
    if target.is_null() || GetDlgCtrlID(target) != ID { return false; }
    let mut tag = 0;
    if windows_sys::Win32::UI::Shell::GetWindowSubclass(target, Some(proc), 1, &mut tag) == 0 { return false; }
    SendMessageW(target, WM_MOUSEWHEEL, msg.wParam, msg.lParam);
    true
}
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::{GetCapture,SetCapture,ReleaseCapture},Shell::GetWindowSubclass};
use windows::Win32::{Foundation::HWND as Window,System::Ole::RevokeDragDrop};

pub(super) unsafe fn register(w: HWND,owner: HWND) {
    if let Err(e)=sh::register_drop(w,owner as isize) { warn(owner,&e.message()); }
}
pub(super) unsafe fn revoke(w: HWND) { let _=RevokeDragDrop(Window(w)); }

unsafe fn panel(w:HWND) -> Option<*mut Nav> {
    let mut data=0;
    if w.is_null() || GetDlgCtrlID(w)!=ID || GetWindowSubclass(w,Some(proc),1,&mut data)==0 { return None; }
    Some(data as *mut Nav)
}

// WM_JOB runs on the receiving browser thread. Only inspect its own overlay.
pub(crate) unsafe fn destination_changed(path: &Path) {
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return; }
    let w = GetDlgItem(list,ID);
    let Some(raw) = panel(w) else { return };
    let nav = &mut *raw;
    // A merge can add entries below the drop folder while its own listing
    // stays identical. Refresh the visible branch through the deepest child.
    for col in &mut nav.cols {
        if !col.path.starts_with(path) || matches!(col.body,Body::Actions(..)) { continue; }
        let Ok(read) = folder::scan(w as usize,col.path.clone()) else { continue };
        // Supersede a scan that started before the job, even if READY is queued.
        if matches!(col.body,Body::Waiting) { nav.pending = Some(read); }
        else { col.reload = Some(read); }
    }
}

pub(crate) unsafe fn same_root(w:HWND) -> bool {
    let Some(raw)=panel(w) else { return false };
    ST.with(|st|st.try_borrow().is_ok_and(|s|s.list==(*raw).list && s.dir==(*raw).root))
}

fn item(s:&Nav,at:(usize,usize)) -> Option<(&Column,&Entry)> {
    let col=s.cols.get(at.0)?;
    if zipx::split_zip(&col.path).is_some() { return None; }
    let Body::Folder(rows)=&col.body else { return None };
    Some((col,rows.get(at.1.checked_sub(1)?)?))
}

// None means a different control. A miss within this overlay must never
// fall through to the underlying native list and copy to its root.
pub(crate) fn target(handle:isize,mut pt:POINT) -> Option<Option<PathBuf>> {
    unsafe {
        let w=handle as HWND;
        let raw=panel(w)?;
        let mut r=RECT::default();
        GetClientRect(w,&mut r);
        ScreenToClient(w,&mut pt);
        let s=&mut *raw;
        let at=s.hit(r,pt.x,pt.y).filter(|&hit|item(s,hit).is_some_and(|(_,e)|e.folder));
        if s.hot!=at { s.hot=at; InvalidateRect(w,null(),0); }
        Some(at.and_then(|hit|item(s,hit)).map(|(col,e)|col.path.join(&e.name)))
    }
}

pub(crate) fn clear(handle:isize) {
    unsafe {
        let w=handle as HWND;
        if let Some(raw)=panel(w) {
            (*raw).hot=None;
            InvalidateRect(w,null(),0);
        }
    }
}

fn point(lp:isize) -> POINT { POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32} }

pub(super) unsafe fn arm(w:HWND,s:&mut Nav,lp:isize) {
    if s.down.and_then(|hit|item(s,hit)).is_some() {
        s.press=Some(point(lp));
        SetCapture(w);
    }
}

pub(super) unsafe fn mouse(w:HWND,msg:u32,wp:usize,lp:isize,s:&mut Nav) -> bool {
    let Some(start)=s.press else { return false };
    match msg {
        WM_MOUSEMOVE if wp&1!=0 => {
            let p=point(lp);
            if (p.x-start.x).abs()<GetSystemMetrics(SM_CXDRAG) && (p.y-start.y).abs()<GetSystemMetrics(SM_CYDRAG) {return false;}
            let file=s.down.take().and_then(|hit|item(s,hit)).map(|(col,e)|col.path.join(&e.name));
            s.press=None;
            let owner=s.owner;
            let changes=s.changes.sender.clone();
            hold::cancel(w);
            hover::cancel(w);
            s.sizing.clear(w);
            ReleaseCapture();
            // OLE pumps messages and can destroy this column. Use only owned
            // values from this point onward.
            if let Some(path)=file {
                match sh::drag(owner,w,std::slice::from_ref(&path)) {
                    Ok(()) => watch_source(w as usize,path,changes),
                    Err(e) => warn(owner,&e.message()),
                }
            }
            return true;
        }
        WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED => {
            s.press=None;
            if msg!=WM_LBUTTONUP {s.down=None;}
            if GetCapture()==w {ReleaseCapture();}
        }
        _=>{}
    }
    false
}

// The accepting pane can own an asynchronous move in another process.
// Never remove a file ourselves or assume that a successful drop means a move.
pub(super) const CHANGED:u32 = WM_APP + 0x68b;
pub(super) struct Changes {
    sender:mpsc::Sender<PathBuf>,
    receiver:mpsc::Receiver<PathBuf>,
}
impl Default for Changes {
    fn default() -> Self {
        let (sender,receiver)=mpsc::channel();
        Self { sender,receiver }
    }
}

fn watch_source(window:usize,file:PathBuf,tx:mpsc::Sender<PathBuf>) {
    use windows_sys::Win32::{Storage::FileSystem::*,System::Threading::WaitForSingleObject,Foundation::{INVALID_HANDLE_VALUE,WAIT_OBJECT_0}};
    use std::os::windows::ffi::OsStrExt;
    // Arm before checking for disappearance to cover both immediate renames
    // and delayed completion. No polling or network I/O on the UI thread.
    let _=std::thread::Builder::new().name("Quick Nav move".into()).spawn(move || unsafe {
        let Some(dir)=file.parent() else {return};
        let wide:Vec<u16>=dir.as_os_str().encode_wide().chain([0]).collect();
        let event=FindFirstChangeNotificationW(wide.as_ptr(),0,FILE_NOTIFY_CHANGE_FILE_NAME|FILE_NOTIFY_CHANGE_DIR_NAME);
        let now=std::time::Instant::now();
        loop {
            if std::fs::symlink_metadata(&file).is_err_and(|err|err.raw_os_error()==Some(2)) {
                if tx.send(file).is_ok() {PostMessageW(window as HWND,CHANGED,0,0);}
                break;
            }
            let remaining=30000u32.saturating_sub(now.elapsed().as_millis() as u32);
            if event==INVALID_HANDLE_VALUE || remaining==0 || WaitForSingleObject(event,remaining)!=WAIT_OBJECT_0
                || FindNextChangeNotification(event)==0 {break;}
        }
        if event!=INVALID_HANDLE_VALUE {FindCloseChangeNotification(event);}
    });
}

pub(super) fn refresh(s:&mut Nav,r:RECT) {
    let page=s.page(r);
    for file in s.changes.receiver.try_iter() {
        let Some(parent)=file.parent() else {continue};
        let Some(c)=s.cols.iter().position(|col|col.path==parent) else {continue};
        let col=&mut s.cols[c];
        let Body::Folder(items)=&mut col.body else {continue};
        let Some(i)=items.iter().position(|e|Some(e.name.as_os_str())==file.file_name()) else {continue};
        items.remove(i);
        let selected=col.selected==Some(i);
        col.selected=col.selected.filter(|&n|n!=i).map(|n|if n>i {n-1} else {n});
        if i<col.top {col.top-=1;}
        col.top=col.top.min(items.len().saturating_sub(page));
        if selected && s.cols.get(c+1).is_some_and(|child|child.path==file) {
            s.cols.truncate(c+1);
            s.pending=None;
        }
        s.hot=None;
        s.down=None;
    }
}
