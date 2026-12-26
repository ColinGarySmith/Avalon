#![allow(unsafe_op_in_unsafe_fn)]
//! Use the dialog manager for modality, tab order and Escape. Paint with the live pane palette.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use winrust_common::t;

#[repr(C, align(4))]
struct Template {
    dialog: DLGTEMPLATE,
    menu: u16,
    class: u16,
    caption: u16,
}

struct Question<'a> {
    title: &'a str,
    message: &'a str,
}

pub(crate) unsafe fn ask(owner: HWND, title: &str, message: &str) -> bool {
    if !look::COMPACT || crate::desk() {
        return MessageBoxW(owner, w(message).as_ptr(), w(title).as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES;
    }
    let mut template: Template = std::mem::zeroed();
    template.dialog.style = WS_POPUP | DS_CENTER as u32;
    let question = Question { title, message };
    // DialogBox is synchronous. The template and question outlive every callback.
    DialogBoxIndirectParamW(ptr::null_mut(), &template.dialog, owner, Some(dialog),
        &question as *const _ as isize) == IDYES as isize
}

fn label(id: i32) -> &'static str {
    if id == IDYES { t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是", es: "Sí", de: "Ja", fr: "Oui", tr: "Evet", tw: "是", ko: "예", uk: "Так") }
    else { t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否", es: "No", de: "Nein", fr: "Non", tr: "Hayır", tw: "否", ko: "아니요", uk: "Ні") }
}

unsafe fn body(dc: HDC, message: &str, flags: u32) -> RECT {
    let mut r = rc(sc(16), sc(44), sc(432), sc(44) + 32767);
    DrawTextW(dc, w(message).as_ptr(), -1, &mut r, DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | flags);
    r
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_INITDIALOG => {
            SetWindowLongPtrW(h, GWLP_USERDATA, lp);
            let q = &*(lp as *const Question);
            SetWindowTextW(h, w(q.title).as_ptr());
            let dc = GetDC(h);
            let old = SelectObject(dc, font(12,400,ui_face()) as HFONT);
            let height = body(dc,q.message,DT_CALCRECT).bottom.max(sc(72)) + sc(60);
            DeleteObject(SelectObject(dc,old));
            ReleaseDC(h,dc);
            SetWindowPos(h,ptr::null_mut(),0,0,sc(448),height,SWP_NOMOVE | SWP_NOZORDER);
            for (id,x) in [(IDNO,340),(IDYES,238)] {
                let button = CreateWindowExW(0, windows_sys::core::w!("BUTTON"), w(label(id)).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                    sc(x), height-sc(42), sc(92), sc(28), h, id as HMENU, ptr::null_mut(), ptr::null());
                if button.is_null() { EndDialog(h,0); return 1; }
            }
            SendMessageW(h, DM_SETDEFID, IDNO as usize, 0);
            SetFocus(GetDlgItem(h,IDNO));
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = std::mem::zeroed();
            let dc = BeginPaint(h,&mut ps);
            let mut r = RECT::default();
            GetClientRect(h,&mut r);
            let p = pal();
            fill(dc,r,p.line,0);
            fill(dc,rc(1,1,r.right-1,r.bottom-1),p.bg,0);
            fill(dc,rc(1,1,r.right-1,sc(30)),look::roles().title,0);
            let data = GetWindowLongPtrW(h,GWLP_USERDATA) as *const Question;
            if let Some(q) = data.as_ref() {
                let old = SelectObject(dc,font(12,400,ui_face()) as HFONT);
                SetBkMode(dc,TRANSPARENT as i32);
                text(dc,q.title,rc(sc(16),0,r.right-sc(16),sc(30)),p.accent,DT_LEFT);
                SetTextColor(dc,p.text);
                body(dc,q.message,0);
                DeleteObject(SelectObject(dc,old));
            }
            EndPaint(h,&ps);
        }
        WM_DRAWITEM => {
            let item = &*(lp as *const DRAWITEMSTRUCT);
            let dc = item.hDC;
            let p = pal();
            let focused = item.itemState & (ODS_SELECTED | ODS_FOCUS) != 0;
            fill(dc,item.rcItem,if focused { p.active } else { p.hover },0);
            let old = SelectObject(dc,font(12,400,ui_face()) as HFONT);
            SetBkMode(dc,TRANSPARENT as i32);
            text(dc,label(item.CtlID as i32),item.rcItem,p.text,DT_CENTER);
            DeleteObject(SelectObject(dc,old));
        }
        WM_COMMAND => {
            let id = (wp & 0xffff) as i32;
            if matches!(id, IDNO | IDCANCEL | IDYES | IDOK) {
                EndDialog(h, if id == IDYES { IDYES as isize } else { IDNO as isize });
            }
        }
        WM_CLOSE => { EndDialog(h,IDNO as isize); }
        _ => return 0,
    }
    1
}
