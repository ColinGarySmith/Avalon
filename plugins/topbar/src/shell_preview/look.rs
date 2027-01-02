use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskLabels { Both, Icons, Text }

#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) labels: TaskLabels,
    pub(super) small: bool,
    pub(super) start_icons: bool,
}

thread_local! {
    static LOOK: Cell<Look> = Cell::new(load());
    static ROLES: Cell<&'static winrust_common::style::phosphor::Roles> = Cell::new(read_roles());
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"WinRust\shell-preview-look.txt"))
}

fn load() -> Look {
    let text = file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut look = Look { labels: TaskLabels::Both, small: false, start_icons: false };
    for line in text.lines() {
        match line {
            "labels=icons" => look.labels = TaskLabels::Icons,
            "labels=text" => look.labels = TaskLabels::Text,
            "small=1" => look.small = true,
            "start-icons=1" => look.start_icons = true,
            _ => {}
        }
    }
    look
}

fn read_roles() -> &'static winrust_common::style::phosphor::Roles {
    use winrust_common::style::phosphor;
    let text = std::env::var_os("APPDATA").and_then(|dir| std::fs::read_to_string(PathBuf::from(dir).join(r"WinRust\explorer-view.txt")).ok()).unwrap_or_default();
    let (theme,levels) = phosphor::parse_saved(&text);
    phosphor::get((theme,levels[theme]))
}

pub(super) fn reload_theme() { ROLES.set(read_roles()); }

pub(crate) fn roles() -> &'static winrust_common::style::phosphor::Roles { ROLES.get() }

pub(super) fn get() -> Look { LOOK.get() }

pub(super) fn save(look: Look) {
    LOOK.set(look);
    let labels = match look.labels { TaskLabels::Both => "both", TaskLabels::Icons => "icons", TaskLabels::Text => "text" };
    if let Some(path) = file() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&path, format!("labels={labels}\nsmall={}\nstart-icons={}\n", u8::from(look.small), u8::from(look.start_icons)));
        }
    }
    unsafe {
        for hwnd in displays::windows() { InvalidateRect(hwnd, null(), 0); }
    }
}
