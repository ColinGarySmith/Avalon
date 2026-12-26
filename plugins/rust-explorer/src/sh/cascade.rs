//! Quick Nav owns the labels. The originating STA owns the menu, command offsets
//! and lazy submenus until the column closes or a command is invoked.
use std::{path::PathBuf, sync::mpsc};
use windows::{core::*, Win32::{Foundation::*, System::Ole::*, UI::{Shell::*,WindowsAndMessaging::*}}};
use super::{clip::ui, menu_util::{command_verb, hide_shell_pins, invoke_shell_verb, strip_system_zip, CMIC_MASK_NOASYNC}};

pub(crate) const UPDATE: u32 = WM_APP + 0x685;
pub(crate) const BRANCH: u32 = 0x10000;

pub(crate) struct Item {
    pub id: u32,
    pub text: String,
    pub verb: String,
    pub divider: bool,
}

enum Request {
    Expand(usize,mpsc::Sender<Vec<Item>>),
    Execute(u32,usize,i32,i32),
}

#[derive(Clone)]
pub(crate) struct Session(mpsc::Sender<Request>);

impl Session {
    pub fn open(w: usize, file: PathBuf, pin: bool, extended: bool) -> Option<Self> {
        let (tx,rx) = mpsc::channel();
        std::thread::Builder::new().name("Avalon file commands".into()).spawn(move || unsafe {
            if OleInitialize(None).is_err() { return; }
            let _ = serve(w,file,pin,extended,rx);
            OleUninitialize();
        }).ok()?;
        Some(Self(tx))
    }

    pub fn rows(&self, key: usize) -> mpsc::Receiver<Vec<Item>> {
        let (tx,rx) = mpsc::channel();
        let _ = self.0.send(Request::Expand(key,tx));
        rx
    }

    pub fn run(&self,id:u32,owner:usize,x:i32,y:i32) -> bool {
        self.0.send(Request::Execute(id,owner,x,y)).is_ok()
    }
}

unsafe fn serve(w:usize,file:PathBuf,pin:bool,extended:bool,rx:mpsc::Receiver<Request>) -> Result<()> {
    unsafe {
        let cm:IContextMenu = ui(HWND::default(), &[file])?;
        let root = CreatePopupMenu()?;
        let _popup = crate::menu::Popup::new(root.0);
        let flags = if extended { CMF_EXTENDEDVERBS } else { CMF_NORMAL };
        cm.QueryContextMenu(root,0,1,0x7fff,flags).ok()?;
        strip_system_zip(root);
        if pin { hide_shell_pins(&cm,root); }
        let mut menus = vec![(root,0)];
        for request in rx {
            match request {
                Request::Expand(key,tx) => {
                    let Some(&(menu,pos)) = menus.get(key) else { continue };
                    if key != 0 {
                        if let Ok(handler) = cm.cast::<IContextMenu2>() {
                            let _ = handler.HandleMenuMsg(WM_INITMENUPOPUP,WPARAM(menu.0 as usize),LPARAM(pos));
                        } else if let Ok(handler) = cm.cast::<IContextMenu3>() {
                            let _ = handler.HandleMenuMsg2(WM_INITMENUPOPUP,WPARAM(menu.0 as usize),LPARAM(pos),None);
                        }
                    }
                    let items = read(&cm,menu,&mut menus);
                    if tx.send(items).is_ok() { let _ = PostMessageW(Some(HWND(w as _)),UPDATE,WPARAM(0),LPARAM(0)); }
                }
                Request::Execute(id,owner,x,y) => {
                    invoke_shell_verb(&cm,HWND(owner as _),id as i32,POINT{x,y},CMIC_MASK_NOASYNC)?;
                    break;
                }
            }
        }
        Ok(())
    }
}

fn clean(label:&str) -> String {
    label.split('\t').next().unwrap_or_default().replace("&&","\0").replace('&',"").replace('\0',"&").trim().to_string()
}

unsafe fn read(cm:&IContextMenu,menu:HMENU,menus:&mut Vec<(HMENU,isize)>) -> Vec<Item> {
    unsafe {
        let mut rows = vec![];
        let mut divider = false;
        for pos in 0..GetMenuItemCount(Some(menu)).max(0) {
            let mut buf = [0u16;1024];
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING,
                dwTypeData: PWSTR(buf.as_mut_ptr()), cch: buf.len() as u32,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu,pos as u32,true,&mut info).is_err() { continue; }
            if info.fType.contains(MFT_SEPARATOR) { divider = true; continue; }
            if info.fState.0 & MFS_DISABLED.0 != 0 { continue; }
            let branch = !info.hSubMenu.is_invalid();
            let (id,verb) = if branch {
                let key = menus.len();
                menus.push((info.hSubMenu,pos as isize));
                (BRANCH+key as u32,String::new())
            } else {
                if !(1..=0x7fff).contains(&info.wID) { continue; }
                (info.wID,command_verb(cm,info.wID as i32).unwrap_or_default())
            };
            let mut text = clean(&String::from_utf16_lossy(&buf[..(info.cch as usize).min(buf.len())]));
            if text.is_empty() { text.clone_from(&verb); }
            if text.is_empty() { continue; }
            rows.push(Item {id,text,verb,divider:std::mem::take(&mut divider)});
        }
        rows
    }
}

#[test]
fn keep_literal_ampersands_and_strip_menu_shortcuts() {
    assert_eq!(clean("&Edit && preview\tCtrl+E"),"Edit & preview");
}
