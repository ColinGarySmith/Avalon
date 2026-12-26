//! One modeless child per pane. Collect the whole batch before touching disk.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::jobs::{resolved::Choice, batch::{Plan, submit}};
use ui::{sc, rc};
use windows_sys::Win32::Graphics::Gdi::*;

struct Panel {
    hwnd: HWND,
    plan: Plan,
    index: usize,
    remaining: usize,
    all: bool,
    key: usize,
    pressed: Option<usize>,
    previous: HWND,
    admin: bool,
}

thread_local! { static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) }; }

pub(crate) fn pending() -> bool { PANEL.with_borrow(Option::is_some) }
pub(crate) fn height() -> i32 {
    PANEL.with_borrow(|s| s.as_ref().map_or(0, |p| sc(if p.remaining > 1 { 130 } else { 106 })))
}

pub(crate) unsafe fn fit(owner: HWND) {
    let hw = PANEL.with_borrow(|s| s.as_ref().map(|p| p.hwnd));
    if let Some(hw) = hw {
        let mut r = RECT::default();
        GetClientRect(owner, &mut r);
        SetWindowPos(hw, HWND_TOP, 0, sc(ui::CHROME_H), panes::width(r.right), height(), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(hw, ptr::null(), 0);
    }
}

unsafe fn layout(owner: HWND) {
    let mut r = RECT::default();
    GetClientRect(owner, &mut r);
    ui::layout_children(r.right, r.bottom);
}

pub(crate) fn review(h: HWND, plan: Plan) -> bool {
    let remaining = plan.items.iter().filter(|i| i.choice == Choice::Ask).count();
    if remaining == 0 && !plan.admin { return submit(h as isize, plan); }
    let index = plan.next().unwrap_or(0);
    let admin = remaining == 0;
    unsafe {
        let class = windows_sys::w!("AvalonCopyConflict");
        let instance = GetModuleHandleW(ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..Default::default() });
        let hwnd = CreateWindowExW(0, class, ptr::null(), WS_CHILD | WS_TABSTOP, 0, 0, 0, 0, h, ptr::null_mut(), instance, ptr::null());
        if hwnd.is_null() { return false; }
        let previous = GetFocus();
        PANEL.set(Some(Panel { hwnd, plan, index, remaining, admin,
            all: false, key: usize::from(admin), pressed: None, previous }));
        layout(h);
        if previous == h || IsChild(h, previous) != 0 && GetWindowThreadProcessId(previous, ptr::null_mut()) == GetWindowThreadProcessId(h, ptr::null_mut()) {
            SetFocus(hwnd);
        }
    }
    true
}

impl Panel {
    fn rect(&self, width: i32, i: usize) -> RECT {
        if i == 4 { return rc(sc(8), sc(70), width - sc(8), sc(94)); }
        let step = (width - sc(12)) / if self.admin { 2 } else { 4 };
        let x = sc(8) + step * i as i32;
        let y = sc(if self.remaining > 1 { 96 } else { 72 });
        rc(x, y, x + step - sc(4), y + sc(26))
    }

    fn count(&self) -> usize { if self.admin { 2 } else if self.remaining > 1 { 5 } else { 4 } }

    unsafe fn paint(&self, dc: HDC, r: RECT, focused: bool) {
        let p = ui::pal();
        let item = &self.plan.items[self.index];
        ui::fill(dc, r, p.bg, 0);
        let font = ui::font(13, 400, ui::ui_face());
        let old = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as i32);
        let (labels, verify, title) = strings();
        let name = item.dst.file_name().unwrap().to_string_lossy();
        let title = if item.folder() && item.compatible() {
            t!("Папка уже существует", "Folder already exists", ja: "フォルダーは既に存在します", pt: "A pasta já existe", zh: "文件夹已存在", cs: "Složka již existuje", es: "La carpeta ya existe", de: "Ordner bereits vorhanden", fr: "Le dossier existe déjà", tr: "Klasör zaten var", tw: "資料夾已存在", ko: "폴더가 이미 있습니다", uk: "Папка вже існує")
        } else { title };
        let lines = if self.admin {
            let heading = t!("Требуются права администратора", "Administrator permission required", ja: "管理者の許可が必要です", pt: "Permissão de administrador necessária", zh: "需要管理员权限", cs: "Nutné oprávnění správce", es: "Se necesita permiso de administrador", de: "Administratorrechte erforderlich", fr: "Autorisation administrateur requise", tr: "Yönetici izni gerekli", tw: "需要系統管理員權限", ko: "관리자 권한 필요", uk: "Потрібен дозвіл адміністратора");
            let mode = jobs::batch::operation(self.plan.cut.is_some());
            let count = self.plan.items.iter().filter(|i| i.choice != Choice::Skip).count();
            [format!("{heading}  ·  {mode} ({count})"), format!("→  {}", item.src.display()), format!("→  {}", self.plan.dir.display())]
        } else {
            [format!("{}  ·  {title}  ·  {name}", jobs::batch::operation(self.plan.cut.is_some())), format!("→  {}   {}", item.details(true), item.src.display()),
                format!("=  {}   {}", item.details(false), item.dst.display())]
        };
        for (n, line) in lines.iter().enumerate() {
            let y = sc(4 + n as i32 * 21);
            ui::text(dc, line, rc(sc(9), y, r.right - sc(8), y + sc(21)), if n == 0 { p.accent } else { p.text }, DT_PATH_ELLIPSIS);
        }
        let both = t!("Сохранить оба", "Keep both", ja: "両方保持", pt: "Manter ambos", zh: "同时保留", cs: "Ponechat oba", es: "Conservar ambos", de: "Beide behalten", fr: "Garder les deux", tr: "İkisini de tut", tw: "全部保留", ko: "둘 다 유지", uk: "Зберегти обидва");
        let cancel = t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати");
        let check = format!("{} {verify}", if self.all { "[x]" } else { "[ ]" });
        let proceed = t!("Продолжить как администратор", "Continue as administrator", ja: "管理者として続行", pt: "Continuar como administrador", zh: "以管理员身份继续", cs: "Pokračovat jako správce", es: "Continuar como administrador", de: "Als Administrator fortfahren", fr: "Continuer comme administrateur", tr: "Yönetici olarak devam et", tw: "以系統管理員身分繼續", ko: "관리자로 계속", uk: "Продовжити як адміністратор");
        let merge = t!("Объединить", "Merge", ja: "結合", pt: "Mesclar", zh: "合并", cs: "Sloučit", es: "Combinar", de: "Zusammenführen", fr: "Fusionner", tr: "Birleştir", tw: "合併", ko: "병합", uk: "Об’єднати");
        let mut buttons = [labels[0], both, labels[1], cancel, &check];
        if !item.compatible() { buttons[2] = "—"; } else if item.folder() { buttons[2] = merge; }
        if self.admin { buttons[0] = proceed; buttons[1] = cancel; }
        for (i, label) in buttons.iter().take(self.count()).enumerate() {
            let b = self.rect(r.right, i);
            let active = self.key == i && focused;
            let bg = winrust_common::style::mix(p.bg, p.accent, if active { 0.32 } else { 0.13 });
            ui::fill(dc, b, bg, 0);
            if active { ui::fill(dc, rc(b.left, b.bottom - sc(2), b.right, b.bottom), p.accent, 0); }
            ui::text(dc, label, b, p.text, DT_CENTER);
        }
        SelectObject(dc, old);
        DeleteObject(font as _);
    }

    fn decide(&mut self, action: usize) -> bool {
        if self.admin { return true; }
        if action == 4 { self.all = !self.all; return false; }
        if action == 3 { return true; }
        let choice = [Choice::Skip, Choice::Both, Choice::Replace][action];
        let item = &self.plan.items[self.index];
        if choice == Choice::Replace && !item.compatible() { return false; }
        self.plan.choose(self.index, choice, self.all);
        self.remaining = self.plan.items.iter().filter(|i| i.choice == Choice::Ask).count();
        self.key = 0;
        if let Some(next) = self.plan.next() { self.index = next; return false; }
        if self.plan.admin {
            let Some(first) = self.plan.items.iter().position(|i| i.choice != Choice::Skip) else { return true };
            self.index = first;
            self.admin = true;
            self.key = 1;
            return false;
        }
        true
    }
}

unsafe fn decide(hw: HWND, action: usize) {
    let owner = GetParent(hw);
    if PANEL.with_borrow_mut(|s| s.as_mut().is_some_and(|p| p.decide(action))) {
        let panel = PANEL.take().unwrap();
        if GetFocus() == hw { SetFocus(if IsChild(owner, panel.previous) != 0 { panel.previous } else { owner }); }
        DestroyWindow(hw);
        layout(owner);
        let accepted = if panel.admin { action == 0 } else { action != 3 };
        let started = accepted && submit(owner as isize, panel.plan);
        if !started || !jobs::busy() { crate::actions::drain_queued(owner); }
    } else {
        layout(owner);
        InvalidateRect(hw, ptr::null(), 0);
    }
}

pub(crate) fn route(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN || !PANEL.with_borrow(|s| s.as_ref().is_some_and(|p| p.hwnd == msg.hwnd)) { return false; }
    unsafe { DispatchMessageW(msg); }
    true
}

unsafe extern "system" fn proc(hw: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_NCDESTROY => { PANEL.set(None); }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hw, &mut ps);
            let mut r = RECT::default();
            GetClientRect(hw, &mut r);
            let focused = GetFocus() == hw;
            PANEL.with_borrow(|s| if let Some(p) = s { p.paint(dc, r, focused); });
            EndPaint(hw, &ps);
            return 0;
        }
        WM_SETFOCUS | WM_KILLFOCUS => { InvalidateRect(hw, ptr::null(), 0); }
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let mut r = RECT::default();
            GetClientRect(hw, &mut r);
            let pt = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            let hit = PANEL.with_borrow(|s| s.as_ref().and_then(|p| (0..p.count()).find(|&i| PtInRect(&p.rect(r.right, i), pt) != 0)));
            if msg == WM_LBUTTONDOWN {
                SetFocus(hw);
                SetCapture(hw);
                PANEL.with_borrow_mut(|s| if let Some(p) = s { p.pressed = hit; p.key = hit.unwrap_or(0); });
                InvalidateRect(hw, ptr::null(), 0);
            } else if GetCapture() == hw {
                ReleaseCapture();
                if let Some(i) = hit.filter(|&i| PANEL.with_borrow(|s| s.as_ref().is_some_and(|p| p.pressed == Some(i)))) { decide(hw, i); }
            }
            return 0;
        }
        WM_KEYDOWN => {
            let action = PANEL.with_borrow_mut(|s| {
                let p = s.as_mut()?;
                match w {
                    27 => return Some(3),
                    13 | 32 => return Some(p.key),
                    37 | 38 => p.key = (p.key + p.count() - 1) % p.count(),
                    9 | 39 | 40 => p.key = (p.key + 1) % p.count(),
                    _ => {}
                }
                None
            });
            if let Some(i) = action { decide(hw, i); } else { InvalidateRect(hw, ptr::null(), 0); }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hw, msg, w, l)
}
