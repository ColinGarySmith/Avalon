//! Window properties expose Avalon tabs to the preview in the same Windows session.
use std::sync::LazyLock;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

const PREFIX: &str = "Avalon.Tab1.";

pub struct Tab {
    pub id: usize,
    pub title: String,
    pub active: bool,
}

pub fn activate_message() -> u32 {
    static MSG: LazyLock<u32> = LazyLock::new(|| unsafe {
        RegisterWindowMessageW(windows_sys::core::w!("Avalon.ActivateTab1"))
    });
    *MSG
}

/// The order and active flag go in the property value. Keep titles within the Windows atom limit.
pub fn property(tab: &Tab, index: usize) -> (String, usize) {
    let mut name = format!("{PREFIX}{}.",tab.id);
    let mut len = name.len();
    for ch in tab.title.chars().filter(|&ch| ch!='\0') {
        len += ch.len_utf16();
        if len>240 { break; }
        name.push(ch);
    }
    (name,1+index*2+usize::from(tab.active))
}

fn decode(name: &str, value: usize) -> Option<(usize,Tab)> {
    let (id,title) = name.strip_prefix(PREFIX)?.split_once('.')?;
    let stored = value.checked_sub(1)?;
    Some((stored/2,Tab { id:id.parse().ok()?,title:title.to_owned(),active:stored%2==1 }))
}

/// # Safety
/// The window handle must identify the browser whose properties are being read.
pub unsafe fn read(window: HWND) -> Vec<Tab> {
    let mut entries: Vec<(usize,Tab)> = Vec::new();
    unsafe { EnumPropsExW(window,Some(collect),&mut entries as *mut _ as isize); }
    entries.sort_by_key(|(index,tab)| (*index,tab.id));
    entries.into_iter().map(|(_,tab)| tab).collect()
}

unsafe extern "system" fn collect(_:HWND,name:*const u16,value:*mut core::ffi::c_void,arg:usize) -> i32 {
    if name as usize<=u16::MAX as usize { return 1; } // integer property names
    unsafe {
        let len=(0..=255).position(|i| *name.add(i)==0).unwrap_or(255);
        let raw=std::slice::from_raw_parts(name,len);
        if raw.iter().copied().take(PREFIX.len()).eq(PREFIX.encode_utf16()) {
            if let Some(tab)=decode(&String::from_utf16_lossy(raw),value as usize) {
                (*(arg as *mut Vec<(usize,Tab)>)).push(tab);
            }
        }
    }
    1
}

#[test]
fn property_round_trips_order_identity_and_unicode_label() {
    let (name,value)=property(&Tab {id:17,title:"Étage.文件".into(),active:true},3);
    let (index,tab)=decode(&name,value).unwrap();
    assert_eq!((index,tab.id,tab.title.as_str(),tab.active),(3,17,"Étage.文件",true));
    assert_eq!(property(&Tab {id:1,title:"😊".repeat(250),active:false},0).0.encode_utf16().count(),240);
    assert!(decode("Elsewhere",value).is_none());
}
