//! Rebuild a provisional branch one level at a time, using the existing asynchronous reader.
use super::*;

pub(crate) fn branch_target() -> Option<PathBuf> {
    let list = ST.with_borrow(|s| s.list);
    let overlay = unsafe { GetDlgItem(list, ID) };
    let mut raw = 0;
    if overlay.is_null() || unsafe { windows_sys::Win32::UI::Shell::GetWindowSubclass(overlay, Some(proc), 1, &mut raw) } == 0 {
        return None;
    }
    unsafe { (*(raw as *const Nav)).cols.last().map(|col| col.path.clone()) }
}

pub(crate) unsafe fn reopen(h:HWND,target:PathBuf) {
    if !enabled() { return; }
    let Some((list,i))=ST.with_borrow(|s| {
        let i = if this_pc(&s.dir) {
            s.rows.iter().position(|row| target.starts_with(Path::new(&row.name)))?
        } else {
            let first = target.strip_prefix(&s.dir).ok()?.iter().next()?;
            s.rows.iter().position(|row| !row.hdr && std::ffi::OsStr::new(&row.name) == first)?
        };
        Some((s.list, i))
    }) else {return};
    SendMessageW(list,LVM_ENSUREVISIBLE,i,0);
    if !create(h,list,i,true) { return; }
    let w=GetDlgItem(list,ID);
    let mut raw=0;
    if !w.is_null() && windows_sys::Win32::UI::Shell::GetWindowSubclass(w,Some(proc),1,&mut raw)!=0 {
        (*(raw as *mut Nav)).resume=Some(target);
    }
}

pub(super) unsafe fn advance(w:HWND,nav:&mut Nav,r:RECT) {
    let Some(dest)=nav.resume.take() else {return};
    let page=nav.page(r);
    let Some(col)=nav.cols.last_mut() else {return};
    let Body::Folder(items)=&col.body else {return};
    let Some(part)=dest.strip_prefix(&col.path).ok().and_then(|p|p.iter().next()) else {return};
    let path = col.path.join(part);
    let Some(i) = items.iter().position(|item| item.name == part
        && (path == dest || item.folder || jobs::is_archive(Path::new(&item.name)))) else { return };
    let folder = items[i].folder;
    col.reveal(i, page);
    let remaining = path != dest;
    nav.append(w, path, folder);
    if remaining { nav.resume = Some(dest); }
}

pub(super) unsafe fn create(owner: HWND, list: HWND, i: usize, focus: bool) -> bool {
    let Some((root, mut path, mut dir)) = ST.with_borrow(|s| {
        s.rows.get(i).filter(|r| !r.hdr).map(|r| (s.dir.clone(), s.dir.join(&r.name), r.dir))
    }) else { return false };
    if showing_drives() {
        let Some(drive) = drive_at(i as isize) else { return false };
        path = drive;
        dir = true;
    }
    if recycle::visible() || ui::searching() || sh::is_portable(&path) || !path.is_absolute() {
        return false;
    }
    let mut row: RECT = std::mem::zeroed();
    let pitch = if SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize
        && SendMessageW(list,LVM_GETITEMRECT,i,&mut row as *mut _ as isize) != 0 {
        (row.bottom-row.top).max(ui::sc(16))
    } else { ui::sc(ui::DETAILS_ROW_H) };
    let mut bounds = RECT::default();
    GetClientRect(list, &mut bounds);
    if bounds.right < ui::sc(145) || bounds.bottom < pitch*2 { return false; }
    let old = GetDlgItem(list, ID);
    if !old.is_null() { DestroyWindow(old); }
    let w = CreateWindowExW(0, windows_sys::core::w!("STATIC"), windows_sys::core::w!("Quick Nav"),
        WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 1, 1, list, ID as HMENU, std::ptr::null_mut(), null());
    if w.is_null() { return false; }
    let data = Box::into_raw(Box::new(Nav { resume: None, keys: Default::default(), sizing: width::Sizing::new(), scrolling: None, files: icons::Files::default(), owner, list, root, cols: vec![], pitch, hot: None, changes: Default::default(), press: None, down: None, pending: None }));
    if SetWindowSubclass(w, Some(proc), 1, data as usize) == 0 {
        drop(Box::from_raw(data));
        DestroyWindow(w);
        return false;
    }
    (*data).append(w, path, dir);
    (*data).publish();
    resize(w);
    let tips = SendMessageW(list,LVM_GETTOOLTIPS,0,0) as HWND;
    if !tips.is_null() { SendMessageW(tips,TTM_POP,0,0); }
    transfer::register(w,owner);
    ShowWindow(w, SW_SHOWNA);
    if focus { PostMessageW(w, FOCUS, 0, 0); }
    true
}

