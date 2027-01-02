//! Interactive taskbar and Start preview alongside Explorer.
use super::*;

mod classic;
mod displays;
mod look;
pub(crate) mod tabs;
use look::TaskLabels;

static ACTIVE: AtomicBool = AtomicBool::new(false);
const CLASS: &str = "WinRustShellPreview";

thread_local! {
    static WINDOWS: RefCell<Vec<Btn>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn active() -> bool {
    ACTIVE.load(Relaxed)
}

pub(super) use look::roles;

pub(super) fn labels() -> bool { look::get().labels != TaskLabels::Icons }
pub(super) fn task_icons() -> bool { look::get().labels != TaskLabels::Text }
pub(super) fn icon_size() -> u32 { if look::get().small { 16 } else { 22 } }

pub(super) fn at_top() -> bool {
    displays::lookup(BAR.load(Relaxed) as HWND).is_none_or(|bar| bar.top)
}

pub(super) unsafe fn bar_rect() -> Option<RECT> {
    let mut rect = zeroed();
    (active() && GetWindowRect(BAR.load(Relaxed) as HWND, &mut rect) != 0).then_some(rect)
}

pub(super) unsafe fn run() {
    let mutex = windows_sys::Win32::System::Threading::CreateMutexW(null(), 0, wide("Local\\WinRustShellPreview").as_ptr());
    if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS { return; }
    ACTIVE.store(true, Relaxed);
    startup::init_dpi_awareness();
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
    input.GdiplusVersion = 1;
    GdiplusStartup(&mut token, &input, null_mut());
    let hi = GetModuleHandleW(null());
    let class = wide(CLASS);
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() };
    if RegisterClassW(&wc) == 0 { return; }
    EXPLORER_UP.store(!GetShellWindow().is_null(), Relaxed);
    fly::init(hi);
    thread::spawn(fly::load_apps);
    read_wifi();
    tick();
    let timer = SetTimer(null_mut(), 0, 500, None);
    if timer == 0 { return; }
    let mut msg: MSG = zeroed();
    while winrust_common::msg::next(&mut msg) {
        if msg.hwnd.is_null() && msg.message == WM_TIMER && msg.wParam == timer {
            tick();
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    KillTimer(null_mut(), timer);
    fly::close_now();
    for hwnd in displays::windows() {
        DestroyWindow(hwnd);
    }
}

unsafe fn create_bar() -> HWND {
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        wide(CLASS).as_ptr(), wide("WinRust Taskbar Preview").as_ptr(), WS_POPUP,
        0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
    );
    if !hwnd.is_null() {
        let square = 1i32; // DWMWCP_DONOTROUND on Windows 11
        DwmSetWindowAttribute(hwnd, 33, &square as *const _ as *const _, size_of::<i32>() as u32);
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE};
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &DWMWA_COLOR_NONE as *const _ as *const _, size_of::<u32>() as u32);
    }
    hwnd
}

unsafe fn tick() {
    displays::sync();
    refresh_buttons();
    let mut buttons=tabs::expand(BTNS.take());
    tag_monitors(&mut buttons);
    WINDOWS.set(buttons);
    read_volume();
    for hwnd in displays::windows() {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn select_bar(hwnd: HWND) {
    if BAR.load(Relaxed) != hwnd as isize {
        fly::close_now();
        BAR.store(hwnd as isize, Relaxed);
    }
    if let Some(bar) = displays::lookup(hwnd) {
        barmon::use_preview_monitor(bar.rect);
    }
}

unsafe fn with_bar(hwnd: HWND, action: impl FnOnce()) {
    let Some(bar) = displays::lookup(hwnd) else { return };
    let mon = mon_id(displays::monitor(bar.rect));
    let buttons = WINDOWS.with_borrow(|buttons| local_buttons(buttons, mon));
    let count = PRIMARY_N.replace(buttons.len());
    let old = BTNS.replace(buttons);
    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
    let scale = SCALE.replace(if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 });
    let bits = SCALE_BITS.swap(SCALE.get().to_bits(), Relaxed);
    action();
    SCALE_BITS.store(bits, Relaxed);
    SCALE.set(scale);
    BTNS.set(old);
    PRIMARY_N.set(count);
}

fn local_buttons(buttons: &[Btn], mon: isize) -> Vec<Btn> {
    buttons.iter().enumerate().filter(|(i, b)| *i == 0 || b.mon == mon && !b.wins.is_empty())
        .map(|(_, b)| b.clone()).collect()
}

pub(super) fn tag_monitors(buttons: &mut [Btn]) {
    for button in buttons {
        if let Some(&hwnd) = button.wins.first() {
            button.mon = unsafe { mon_id(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) };
        }
    }
}

#[cfg(test)]
#[test]
fn each_display_shows_start_and_only_its_running_windows() {
    let row = |mon, title, wins| Btn { tab: None, pin: None, wins, icon: null_mut(), mon, title: String::from(title) };
    let mut all = vec![
        row(0, "Start", vec![]),
        row(2, "Editor", vec![1usize as HWND]),
        row(3, "Browser", vec![2usize as HWND]),
        row(2, "Idle pin", vec![]),
    ];
    let labels = |all: &[Btn], mon| local_buttons(all, mon).into_iter().map(|b| b.title).collect::<Vec<_>>();
    assert_eq!(labels(&all, 2), ["Start", "Editor"]);
    assert_eq!(labels(&all, 3), ["Start", "Browser"]);
    all[1].mon = 3;
    assert_eq!(labels(&all, 2), ["Start"]);
    assert_eq!(labels(&all, 3), ["Start", "Editor", "Browser"]);
}

unsafe fn context_menu(hwnd: HWND, x: i32) {
    select_bar(hwnd);
    let top = at_top();
    let label = if top { t!("Переместить вниз", "Move to bottom", tw: "移至底部") } else { t!("Переместить вверх", "Move to top", tw: "移至頂端") };
    let look = look::get();
    let marked = |name: &str, current: bool| fly::MItem::new(format!("{} {name}", if current { "[x]" } else { "[ ]" }));
    let items = vec![
        fly::MItem::new(label),
        fly::MItem::new(t!("Закрыть предпросмотр", "Close preview", tw: "關閉預覽")),
        marked(t!("Значки и заголовки", "Icons and titles", tw: "圖示與標題"), look.labels == TaskLabels::Both).sep(),
        marked(t!("Только значки", "Icons only", tw: "僅圖示"), look.labels == TaskLabels::Icons),
        marked(t!("Только заголовки", "Titles only", tw: "僅標題"), look.labels == TaskLabels::Text),
        marked(t!("Маленькие значки", "Small icons", tw: "小圖示"), look.small).sep(),
        marked(t!("Значки в меню «Пуск»", "Show icons in Start", tw: "在開始功能表顯示圖示"), look.start_icons),
        fly::MItem::new(t!("Классическое меню «Пуск»","Classic Start menu", tw: "傳統開始功能表")),
    ];
    let cx = bar_rect().map_or(x, |r| r.left + x);
    fly::menu(cx, None, items, move |i| {
        match i {
            0 => displays::set_edge(hwnd, !top),
            1 => PostQuitMessage(0),
            2 => look::save(look::Look { labels: TaskLabels::Both, ..look }),
            3 => look::save(look::Look { labels: TaskLabels::Icons, ..look }),
            4 => look::save(look::Look { labels: TaskLabels::Text, ..look }),
            5 => look::save(look::Look { small: !look.small, ..look }),
            6 => look::save(look::Look { start_icons: !look.start_icons, ..look }),
            7 => classic::show(hwnd),
            _ => {}
        }
    });
    fly::menu_keys(vec!["m", "q", "b", "i", "t", "s", "p", "c"]);
    fly::invalidate();
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    match msg {
        WM_PAINT => with_bar(hwnd, || {
            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            ScreenToClient(hwnd, &mut pt);
            let previous = HOT.replace(hit(hwnd, pt.x, pt.y));
            paint(hwnd);
            HOT.set(previous);
        }),
        WM_ERASEBKGND => return 1,
        WM_TIMER if wp == 4 => { InvalidateRect(hwnd, null(), 0); }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut track);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_MOUSELEAVE => {
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONUP => with_bar(hwnd, || match hit(hwnd, x, y) {
            0 => {
                select_bar(hwnd);
                classic::open_in_avalon(hwnd, None);
            }
            slot @ 1.. if !tabs::click(slot) => click(slot, true, false),
            _ => {}
        }),
        WM_RBUTTONUP => with_bar(hwnd, || context_menu(hwnd, x)),
        WM_MEASUREITEM if lp != 0 => return classic::measure(lp),
        WM_DRAWITEM if lp != 0 => return classic::draw(lp),
        START_CHANGED => { InvalidateRect(hwnd, null(), 0); }
        m if m!=0 && m==winrust_common::style::phosphor::changed_message() => {
            look::reload_theme();
            InvalidateRect(hwnd,null(),0);
        }
        WM_CLOSE => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
