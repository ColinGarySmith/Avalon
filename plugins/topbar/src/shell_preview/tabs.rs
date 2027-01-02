use super::*;
use winrust_common::avalon_tabs;

#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub pane: HWND,
    pub id: usize,
    pub active: bool,
}

pub(super) fn expand(buttons: Vec<Btn>) -> Vec<Btn> {
    buttons.into_iter().flat_map(|button| {
        let mut tabs = Vec::new();
        let mut ordinary = Vec::new();
        for &owner in &button.wins {
            unsafe {
                let class=windows_sys::core::w!("RustExplorer");
                let mut name=[0u16;24];
                let n=GetClassNameW(owner,name.as_mut_ptr(),name.len() as i32).max(0) as usize;
                if !name[..n].iter().copied().eq("RustExplorer".encode_utf16()) {
                    ordinary.push(owner);
                    continue;
                }
                let first = tabs.len();
                let mut pane=owner;
                loop {
                    for tab in avalon_tabs::read(pane) {
                        let mut row=button.clone();
                        row.wins=vec![owner];
                        row.pin=None;
                        row.title=tab.title;
                        row.tab=Some(Target { pane,id:tab.id,active:tab.active });
                        tabs.push(row);
                    }
                    pane=FindWindowExW(owner,if pane==owner {null_mut()} else {pane},class,null());
                    if pane.is_null() { break; }
                }
                if tabs.len()==first { ordinary.push(owner); }
            }
        }
        if tabs.is_empty() { tabs.push(button); }
        else if !ordinary.is_empty() { tabs.push(Btn { wins:ordinary,..button }); }
        tabs
    }).collect()
}

pub(super) unsafe fn click(slot: i32) -> bool {
    let target=BTNS.with_borrow(|buttons| {
        let b=buttons.get(slot as usize)?;
        Some((*b.wins.first()?,b.tab?))
    });
    let Some((owner,tab))=target else {return false;};
    unsafe {
        let message=avalon_tabs::activate_message();
        if message!=0 && PostMessageW(owner,message,tab.pane as usize,tab.id as isize)!=0 {
            bring(owner);
        }
    }
    true
}

pub(crate) fn focused() -> HWND {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..GUITHREADINFO::default() };
    unsafe { GetGUIThreadInfo(0,&mut info); }
    info.hwndFocus
}

pub(crate) unsafe fn active(button:&Btn, foreground:HWND, focused:HWND) -> bool {
    if !button.wins.contains(&foreground) { return false; }
    let Some(tab)=button.tab else { return true; };
    tab.active && (tab.pane==focused || (focused.is_null() && tab.pane==foreground) || unsafe { IsChild(tab.pane,focused)!=0 })
        && (tab.pane!=foreground || !unsafe { browser_child(foreground,focused) })
}

unsafe fn browser_child(owner:HWND,focused:HWND)->bool {
    unsafe {
        let mut pane=null_mut();
        loop {
            pane=FindWindowExW(owner,pane,windows_sys::core::w!("RustExplorer"),null());
            if pane.is_null() {return false;}
            if pane==focused || IsChild(pane,focused)!=0 {return true;}
        }
    }
}
