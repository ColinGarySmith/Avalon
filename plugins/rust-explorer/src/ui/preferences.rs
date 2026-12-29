use super::*;

#[derive(Clone, Copy)]
struct Preferences {
    toolbar: toolbar::Toolbar,
    nav_width: i32,
    nav_root_width: i32,
    show_hidden: bool,
    hover_ms: u32,
    action_column: bool,
    full_row_select: bool,
    columns: [i32; 3],
    bin_columns: [i32; 3],
    bin_sort: (usize, bool),
    hidden_nav: u8,
    amounts: [u8; 6],
    theme: usize,
    levels: [u8; 6],
}

thread_local! {
    static PREFS: Cell<Preferences> = Cell::new(read());
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("APPDATA")?).join(r"WinRust\explorer-view.txt"))
}

fn read() -> Preferences {
    let mut p = Preferences { toolbar: toolbar::Toolbar::default(), amounts: [50; 6], nav_width: 212, nav_root_width: 239, show_hidden: false, hover_ms: 0, action_column: false, full_row_select: !look::COMPACT, columns: [0; 3], bin_columns: [340, 170, 110], bin_sort: (2, false), hidden_nav: 0, theme: 0, levels: [100; 6] };
    if let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) {
        // A legacy global switch supplies defaults until per-palette values are saved.
        if text.lines().filter_map(|line| line.split_once('=')).any(|(k,v)| k.trim() == "tint_icons" && v.trim() == "false") {
            p.amounts.fill(0);
        }
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key.trim() {
                "toolbar" => p.toolbar = toolbar::Toolbar::parse(value),
                "quick_nav_width" => p.nav_width = value.trim().parse::<i32>().unwrap_or(212).clamp(128, 800),
                "quick_nav_root_width" => p.nav_root_width = value.trim().parse::<i32>().unwrap_or(239).clamp(99, 800),
                "show_hidden" => p.show_hidden = value.trim()=="true",
                "quick_nav_hover_ms" => p.hover_ms = value.trim().parse::<u32>().unwrap_or(0).min(5000),
                "action_column" => p.action_column = value.trim() == "true",
                "full_row_select" => if let Ok(on) = value.trim().parse() { p.full_row_select = on; },
                "icon_tint" => for (level, value) in p.amounts.iter_mut().zip(value.split(',')) {
                    if let Ok(v) = value.trim().parse::<u8>() { *level = v.min(100); }
                },
                "theme" => if let Some(i) = winrust_common::style::phosphor::NAMES.iter().position(|name| name.eq_ignore_ascii_case(value.trim())) { p.theme = i; },
                "intensity" => for (level, v) in p.levels.iter_mut().zip(value.split(',')) {
                    if let Ok(amount) = v.trim().parse::<u8>() { *level = amount.clamp(60, 120); }
                },
                "hidden_nav" => if let Ok(mask) = value.trim().parse::<u8>() { p.hidden_nav = mask & 31; },
                "detail_columns" | "bin_columns" => {
                    let mut fields = value.split(',').map(|v| v.trim().parse::<i32>().ok().filter(|v| (1..=8192).contains(v)));
                    if let [Some(Some(a)), Some(Some(b)), Some(Some(c))] = [fields.next(), fields.next(), fields.next()] {
                        if key.trim() == "bin_columns" { p.bin_columns = [a, b, c]; }
                        else { p.columns = [a, b, c]; }
                    }
                }
                "bin_sort" => {
                    if let Some((column, ascending)) = value.split_once(',') {
                        if let (Ok(c @ 0..=3), Ok(asc)) = (column.trim().parse(), ascending.trim().parse()) {
                            p.bin_sort = (c, asc);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    p
}

fn update(edit: impl FnOnce(&mut Preferences)) {
    let mut p = read();
    edit(&mut p);
    PREFS.set(p);
    if let Some(path) = file() {
        let [a, b, c] = p.columns;
        let [location, deleted, size] = p.bin_columns;
        let (sort, ascending) = p.bin_sort;
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&path, format!("toolbar = {}\nicon_tint = {}\nquick_nav_width = {}\nquick_nav_root_width = {}\nshow_hidden = {}\nquick_nav_hover_ms = {}\naction_column = {}\nfull_row_select = {}\ndetail_columns = {a}, {b}, {c}\nbin_columns = {location}, {deleted}, {size}\nbin_sort = {sort}, {ascending}\nhidden_nav = {}\ntheme = {}\nintensity = {}\n", p.toolbar.encode(), p.amounts.map(|v| v.to_string()).join(", "), p.nav_width, p.nav_root_width, p.show_hidden, p.hover_ms, p.action_column, p.full_row_select, p.hidden_nav, winrust_common::style::phosphor::NAMES[p.theme], p.levels.map(|level| level.to_string()).join(", ")));
        }
    }
}

pub(crate) fn init_hidden() { crate::SHOW_HIDDEN.store(PREFS.get().show_hidden,std::sync::atomic::Ordering::Relaxed); }
pub(crate) fn toggle_hidden(h: HWND) {
    let show = !crate::SHOW_HIDDEN.load(std::sync::atomic::Ordering::Relaxed);
    update(|p| p.show_hidden=show);
    init_hidden();
    crate::reload(h);
}
pub(crate) fn nav_width() -> i32 { PREFS.get().nav_width }
pub(crate) fn save_nav_width(width: i32) { update(|p| p.nav_width = width); }
pub(crate) fn nav_root_width() -> i32 { PREFS.get().nav_root_width }
pub(crate) fn save_nav_root_width(width: i32) { update(|p| p.nav_root_width = width); }
pub(crate) fn hover_ms() -> u32 { PREFS.get().hover_ms }
pub(crate) fn set_hover_ms(ms: u32) { update(|p| p.hover_ms = ms); }
pub(crate) fn action_column() -> bool { look::COMPACT && PREFS.get().action_column }
pub(crate) fn toggle_actions() { update(|p| p.action_column = !p.action_column); }
pub(crate) fn full_row_select() -> bool { PREFS.get().full_row_select }
pub(crate) fn set_full_row_select(on: bool) { update(|p| p.full_row_select = on); }
pub(crate) fn columns() -> [i32; 3] { PREFS.get().columns.map(sc) }
pub(crate) fn save_columns(cols: [i32; 3]) {
    update(|p| p.columns = cols.map(|c| (c as f32 / scale()).round() as i32));
}

pub(crate) fn bin_columns() -> [i32; 3] { PREFS.get().bin_columns.map(sc) }
pub(crate) fn save_bin_columns(cols: [i32; 3]) {
    update(|p| p.bin_columns = cols.map(|c| ((c as f32 / scale()).round() as i32).clamp(1, 8192)));
}
pub(crate) fn bin_sort() -> (usize, bool) { PREFS.get().bin_sort }
pub(crate) fn save_bin_sort(column: usize, ascending: bool) {
    update(|p| p.bin_sort = (column, ascending));
}

pub(crate) fn nav_visible(index: usize) -> bool { PREFS.get().hidden_nav & (1 << index) == 0 }
pub(crate) fn toggle_nav(index: usize) {
    update(|p| p.hidden_nav ^= 1 << index);
}

pub(crate) fn colours() -> (usize, u8) { let p = PREFS.get(); (p.theme, p.levels[p.theme]) }
pub(crate) fn select_colours(index: usize, level: u8) {
    update(|p| { p.theme = index; p.levels[index] = level; });
}
pub(crate) fn choose(index: usize) { update(|p| p.theme = index); }
pub(crate) fn reload_colours() { PREFS.set(read()); }

pub(crate) fn tint() -> bool { strength() != 0 }
pub(super) fn strength() -> u8 { let p = PREFS.get(); p.amounts[p.theme] }
pub(super) fn preview(amount: u8) {
    let mut p = PREFS.get();
    p.amounts[p.theme] = amount.min(100);
    PREFS.set(p);
}
pub(super) fn save_strength() {
    let index = PREFS.get().theme;
    let amount = strength();
    update(|p| p.amounts[index] = amount);
}

pub(super) fn toolbar() -> toolbar::Toolbar { PREFS.get().toolbar }
pub(super) fn save_toolbar(bar: toolbar::Toolbar) { update(|p| p.toolbar = bar); }
