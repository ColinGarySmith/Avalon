use super::*;
use winrust_common::avalon_tabs::{self, Tab as PublicTab};

thread_local! {
    static PUBLISHED: RefCell<Vec<(String,usize)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn refresh(browser: HWND) {
    if !ui::look::COMPACT || desk() || browser.is_null() { return; }
    let next: Vec<_> = ST.with_borrow(|s| s.tabs.iter().enumerate().map(|(i,t)| {
        avalon_tabs::property(&PublicTab {id:t.id,title:label(&t.dir),active:i==s.active},i)
    }).collect());
    PUBLISHED.with_borrow_mut(|old| unsafe {
        for (key,_) in old.iter().filter(|(key,_)| !next.iter().any(|(name,_)| name==key)) {
            RemovePropW(browser,w(key).as_ptr());
        }
        for (key,value) in next.iter().filter(|entry| !old.contains(entry)) {
            SetPropW(browser,w(key).as_ptr(),*value as HANDLE);
        }
        *old=next;
    });
}

pub(super) unsafe fn activate(h: HWND, msg: u32, wp: usize, lp: isize) {
    let browser=wp as HWND;
    let peer=RIGHT.get();
    if browser==h {
        let index=ST.with_borrow(|s|s.tabs.iter().position(|tab|tab.id==lp as usize));
        let Some(index)=index else {return;};
        unsafe {
            if IsWindowEnabled(h)==0 { return; }
            if right_only() { change_split(h,false); }
            let focus=GetFocus();
            // Focus the browser before restoring its view. Focusing the list afterwards
            // would dismiss the Quick Nav cascade that tab_select just reopened.
            if focus!=h && IsChild(h,focus)==0 ||
                (!embedded() && !peer.is_null() && (focus==peer || IsChild(peer,focus)!=0)) {
                if recycle::visible() { recycle::focus_list(); }
                else { SetFocus(ST.with_borrow(|s|s.list)); }
            }
        }
        tab_select(h,index);
    } else if !peer.is_null() && browser==peer {
        unsafe {
            if MODE.get()==Mode::Left { change_split(h,true); }
            PostMessageW(peer,msg,wp,lp);
        }
    }
}

pub(super) unsafe fn clear(h: HWND) {
    for (key,_) in PUBLISHED.take() {
        unsafe { RemovePropW(h,w(&key).as_ptr()); }
    }
}
