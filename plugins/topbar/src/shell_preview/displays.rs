use super::*;
use windows_sys::Win32::Graphics::Gdi::MonitorFromRect;
use windows_sys::Win32::UI::HiDpi::GetDpiForMonitor;

#[derive(Clone)]
pub(super) struct DisplayBar {
    device: String,
    pub(super) rect: [i32; 4],
    pub(super) hwnd: HWND,
    pub(super) top: bool,
}

thread_local! {
    static BARS: RefCell<Vec<DisplayBar>> = const { RefCell::new(Vec::new()) };
    static EDGES: RefCell<HashMap<String, bool>> = RefCell::new(load_edges());
}

fn settings_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"WinRust\shell-preview-edges.txt"))
}

fn load_edges() -> HashMap<String, bool> {
    settings_file().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (device, edge) = line.split_once('\t')?;
            match edge { "top" => Some((device.to_owned(), true)), "bottom" => Some((device.to_owned(), false)), _ => None }
        })
        .collect()
}

pub(super) fn set_edge(hwnd: HWND, top: bool) {
    let Some(bar) = lookup(hwnd) else { return };
    EDGES.with_borrow_mut(|edges| { edges.insert(bar.device, top); });
    if let Some(path) = settings_file() {
        let mut rows = EDGES.with_borrow(|edges| edges.iter().map(|(device, &top)| {
            format!("{device}\t{}\n", if top { "top" } else { "bottom" })
        }).collect::<Vec<_>>());
        rows.sort_unstable();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&path, rows.concat());
        }
    }
    unsafe { sync(); }
}

pub(super) fn lookup(hwnd: HWND) -> Option<DisplayBar> {
    BARS.with_borrow(|bars| bars.iter().find(|bar| bar.hwnd == hwnd).cloned())
}

pub(super) fn windows() -> Vec<HWND> {
    BARS.with_borrow(|bars| bars.iter().map(|bar| bar.hwnd).collect())
}

pub(super) unsafe fn monitor(rect: [i32; 4]) -> HMONITOR {
    let [left, top, right, bottom] = rect;
    MonitorFromRect(&RECT { left, top, right, bottom }, MONITOR_DEFAULTTONEAREST)
}

pub(super) unsafe fn sync() {
    let mut old = BARS.take();
    let mut bars = Vec::new();
    for (device, rect, _) in barmon::all() {
        let top = EDGES.with_borrow(|edges| edges.get(&device).copied().unwrap_or(true));
        let hwnd = if let Some(i) = old.iter().position(|b| b.device == device && IsWindow(b.hwnd) != 0) {
            old.swap_remove(i).hwnd
        } else {
            create_bar()
        };
        if !hwnd.is_null() {
            bars.push(DisplayBar { device, rect, hwnd, top });
        }
    }
    BARS.set(bars.clone());
    if let Some(owner) = bars.iter().find(|bar| BAR.load(Relaxed) == bar.hwnd as isize) {
        barmon::use_preview_monitor(owner.rect);
    } else if BAR.load(Relaxed) != 0 {
        fly::close_now();
        BAR.store(0, Relaxed);
    }
    for bar in old {
        DestroyWindow(bar.hwnd);
    }
    for bar in bars {
        place(&bar);
        if IsWindowVisible(bar.hwnd) == 0 {
            ShowWindow(bar.hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

unsafe fn place(bar: &DisplayBar) {
    let mon = monitor(bar.rect);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) == 0 { return; }
    let (mut dpi, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(mon, 0, &mut dpi, &mut dy);
    let height = (32 * dpi as i32 + 48) / 96;
    let [left, top, right, bottom] = dock_rect(mi.rcWork, height, bar.top);
    let mut current: RECT = zeroed();
    GetWindowRect(bar.hwnd, &mut current);
    if [current.left, current.top, current.right, current.bottom] != [left, top, right, bottom] {
        if BAR.load(Relaxed) == bar.hwnd as isize { fly::close_now(); }
        SetWindowPos(bar.hwnd, HWND_TOPMOST, left, top, right - left, bottom - top, SWP_NOACTIVATE);
    }
}

fn dock_rect(work: RECT, height: i32, at_top: bool) -> [i32; 4] {
    let top = if at_top { work.top } else { work.bottom - height };
    [work.left, top, work.right, top + height]
}

#[cfg(test)]
#[test]
fn dock_fills_the_work_edge_on_monitors_with_negative_coordinates() {
    let work = RECT { left: -1920, top: -1040, right: 0, bottom: 0 };
    assert_eq!(dock_rect(work, 32, true), [-1920, -1040, 0, -1008]);
    assert_eq!(dock_rect(work, 32, false), [-1920, -32, 0, 0]);
}
