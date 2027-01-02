#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

pub(crate) fn runnable(name: &std::ffi::OsStr) -> bool {
    Path::new(name).extension().and_then(std::ffi::OsStr::to_str).is_some_and(|ext|
        ["exe","com","scr","bat","cmd","ps1","msc","cpl","lnk","url","appref-ms"]
            .iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
}

pub(super) fn mark(row: RECT) -> RECT {
    let right = row.right-ui::sc(5);
    RECT {left:right-ui::sc(20),right,..row}
}

pub(crate) unsafe fn paint(dc:HDC,area:RECT,folder:bool) {
    if folder {
        ui::text(dc,"›",area,ui::pal().dim,DT_CENTER);
        return;
    }
    let half = ui::sc(5).min((area.bottom-area.top)/2);
    let (x,y) = ((area.left+area.right)/2,(area.top+area.bottom)/2);
    let vertices = [POINT{x:x-half+1,y:y-half},POINT{x:x+half+1,y},POINT{x:x-half+1,y:y+half}];
    let brush = GetStockObject(DC_BRUSH);
    let old = SelectObject(dc,brush);
    let pen = SelectObject(dc,GetStockObject(NULL_PEN));
    let color = SetDCBrushColor(dc,ui::pal().text);
    Polygon(dc,vertices.as_ptr(),vertices.len() as i32);
    SetDCBrushColor(dc,color);
    SelectObject(dc,pen);
    SelectObject(dc,old);
}

thread_local! {
    static PRESS: Cell<Option<(HWND,usize,usize)>> = const { Cell::new(None) };
}

unsafe fn input(w:HWND,msg:u32,wp:usize,at: impl FnOnce()->Option<(usize,usize)>) -> Option<Option<(usize,usize)>> {
    match msg {
        WM_LBUTTONDBLCLK => at().map(|_| None),
        WM_LBUTTONDOWN if wp&0x1f==1 => {
            let (col,row)=at()?;
            PRESS.set(Some((w,col,row)));
            hover::cancel(w);
            hold::cancel(w);
            SetCapture(w);
            Some(None)
        }
        WM_LBUTTONUP => {
            let (_,col,row)=PRESS.get().filter(|p|p.0==w)?;
            PRESS.set(None);
            ReleaseCapture();
            Some(at().filter(|&hit| hit==(col,row)))
        }
        WM_CANCELMODE | WM_CAPTURECHANGED | WM_NCDESTROY => {
            if PRESS.get().is_some_and(|p|p.0==w) {
                PRESS.set(None);
                if msg==WM_CANCELMODE { ReleaseCapture(); }
            }
            None
        }
        _ => None,
    }
}

pub(super) unsafe fn panel(w:HWND,msg:u32,wp:usize,lp:isize,s:&mut Nav,r:RECT) -> bool {
    let (x,y)=(lp as i16 as i32,(lp>>16) as i16 as i32);
    let hit = || {
        let (c,row)=s.hit(r,x,y)?;
        let col=&s.cols[c];
        let Body::Folder(items)=&col.body else { return None };
        let item=items.get(row.checked_sub(1)?)?;
        let area=mark(RECT{right:s.row_edge(r,c),top:0,bottom:r.bottom,..s.rect(r,c)});
        (!item.folder && runnable(&item.name) && ui::inside(&area,x,y)).then_some((c,row))
    };
    let Some(action)=input(w,msg,wp,hit) else {return false};
    if let Some((c,row))=action {
        let col=&s.cols[c];
        let Body::Folder(items)=&col.body else {return true};
        let path=col.path.join(&items[row-1].name);
        if s.cols.get(c+1).is_none_or(|next| next.path!=path) {
            choose(w,s,c,row);
        }
        let owner=s.owner;
        s.publish();
        InvalidateRect(w,null(),0);
        activate(owner,path,false);
    }
    true
}

pub(crate) unsafe fn root_mark(list:HWND,row:RECT) -> RECT {
    let overlay=GetDlgItem(list,ID);
    let right=if overlay.is_null() { SendMessageW(list,LVM_GETCOLUMNWIDTH,0,0) as i32 }
        else { root_edge(list,overlay) };
    mark(RECT{right,..row})
}

pub(super) unsafe fn root(w:HWND,msg:u32,wp:usize,lp:isize) -> bool {
    if desk() || ui::searching() || recycle::visible() { return false; }
    let point=POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32};
    let hit=|| {
        let mut h=LVHITTESTINFO{pt:point,..std::mem::zeroed()};
        let i=usize::try_from(SendMessageW(w,LVM_SUBITEMHITTEST,0,&mut h as *mut _ as isize)).ok()?;
        let mut row=RECT{left:LVIR_BOUNDS as i32,..RECT::default()};
        if SendMessageW(w,LVM_GETITEMRECT,i,&mut row as *mut _ as isize)==0
            || !ui::inside(&root_mark(w,row),point.x,point.y) {return None;}
        ST.with_borrow(|s|s.rows.get(i).filter(|row| !row.hdr && !row.dir && runnable(std::ffi::OsStr::new(&row.name))).map(|_|(0,i)))
    };
    let Some(action)=input(w,msg,wp,hit) else {return false};
    if let Some((_,i))=action {
        let (path,name)=ST.with_borrow(|s| (s.dir.join(&s.rows[i].name),s.rows[i].name.clone()));
        let owner=GetParent(w);
        crate::startup::select_row(&name);
        if branch_target().as_ref()!=Some(&path) { create(owner,w,i,false); }
        activate(owner,path,false);
    }
    true
}

#[test]
fn direct_launch_is_limited_to_executables_and_shortcuts() {
    for (name, expected) in [("Editor.EXE",true),("Éditeur.lnk",true),("site.url",true),("script.ps1",true),("notes.txt",false),("fake.exe.zip",false)] {
        assert_eq!(runnable(std::ffi::OsStr::new(name)),expected);
    }
}
