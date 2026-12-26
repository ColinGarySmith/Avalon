use super::*;
use std::path::Path;

const PROGRAMS: &str = r"Microsoft\Windows\Start Menu\Programs";
const CATEGORIES: [&str; 2] = ["Games", "Servers"];

pub(super) enum Action {
    Launch(PathBuf),
    OpenFolder(PathBuf),
    ChooseFolder(&'static str),
    ResetFolder(&'static str),
    Search,
    ThisPc,
    Run,
    Power(u8, i18n::power::Action),
}

pub(super) enum Entry {
    Folder(String, Vec<Entry>),
    Item(String, Action),
    Empty,
}

impl Entry {
    pub(super) fn label(&self) -> &str {
        match self {
            Self::Folder(label, _) | Self::Item(label, _) => label,
            Self::Empty => t!("Нет ярлыков", "No shortcuts yet"),
        }
    }
}

pub(super) fn menu() -> Vec<Entry> {
    let user = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(PROGRAMS));
    let machine = std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join(PROGRAMS));
    let mut apps = Vec::new();
    let mut categories = [Vec::new(), Vec::new()];
    for root in user.iter().chain(machine.iter()) {
        read_folder(root, &mut apps, false, true, 0);
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if let Some(index) = CATEGORIES.iter().position(|name| entry.file_name().eq_ignore_ascii_case(name)) {
                read_folder(&entry.path(), &mut categories[index], true, false, 0);
            }
        }
    }
    // AppsFolder entries without a physical shortcut, such as packaged Windows apps.
    for (label, path) in fly::preview_apps() {
        if path.starts_with(r"shell:AppsFolder\") {
            push_item(&mut apps, label, PathBuf::from(path));
        }
    }
    let [games, servers] = categories;
    use i18n::power::Action as Power;
    let power = [(1, Power::Sleep), (2, Power::Restart), (3, Power::ShutDown)]
        .into_iter().map(|(id, action)| Entry::Item(power_verb(id).into(), Action::Power(id, action))).collect();
    vec![
        category("Apps", t!("Приложения", "Apps"), apps, user.clone()),
        category("Games", t!("Игры", "Games"), games, user.as_ref().map(|p| p.join("Games"))),
        category("Servers", t!("Серверы", "Servers"), servers, user.as_ref().map(|p| p.join("Servers"))),
        Entry::Item(t!("Этот компьютер", "This PC", ja: "PC", pt: "Este Computador", zh: "此电脑", es: "Este equipo", de: "Dieser PC", fr: "Ce PC", tr: "Bu Bilgisayar", tw: "本機", cs: "Tento počítač", ko: "내 PC", uk: "Цей ПК").into(), Action::ThisPc),
        Entry::Item(t!("Параметры", "Settings", ja: "設定", pt: "Configurações", zh: "设置", es: "Configuración", de: "Einstellungen", fr: "Paramètres", tr: "Ayarlar", tw: "設定", cs: "Nastavení", ko: "설정", uk: "Параметри").into(), Action::Launch(PathBuf::from("ms-settings:"))),
        Entry::Item(t!("Выполнить…", "Run…", ja: "ファイル名を指定して実行…", pt: "Executar…", zh: "运行…", es: "Ejecutar…", de: "Ausführen…", fr: "Exécuter…", tr: "Çalıştır…", tw: "執行…", cs: "Spustit…", ko: "실행…", uk: "Виконати…").into(), Action::Run),
        Entry::Item(t!("Поиск приложений…", "Search apps…").into(), Action::Search),
        Entry::Folder(t!("Питание", "Power").into(), power),
    ]
}

fn category(name: &'static str, label: &str, mut rows: Vec<Entry>, default_folder: Option<PathBuf>) -> Entry {
    let custom = source_file(name).and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|path| !path.is_empty()).map(PathBuf::from);
    if let Some(path) = &custom {
        rows.clear();
        read_folder(path, &mut rows, name != "Apps", false, 0);
    }
    sort(&mut rows);
    if rows.is_empty() { rows.push(Entry::Empty); }
    let customized = custom.is_some();
    if let Some(path) = custom.or(default_folder) {
        rows.push(Entry::Item(t!("Открыть папку ярлыков", "Open shortcuts folder").into(), Action::OpenFolder(path)));
    }
    rows.push(Entry::Item(t!("Выбрать папку ярлыков…", "Choose shortcuts folder…").into(), Action::ChooseFolder(name)));
    if customized {
        rows.push(Entry::Item(t!("Папка по умолчанию", "Use default shortcuts").into(), Action::ResetFolder(name)));
    }
    Entry::Folder(label.into(), rows)
}

fn source_file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("WinRust").join(format!("shell-preview-source-{name}.txt")))
}

pub(super) fn save_source(name: &str, source: &str) {
    if let Some(file) = source_file(name) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&file, source);
        }
    }
}

fn read_folder(dir: &Path, rows: &mut Vec<Entry>, extra_shortcuts: bool, root: bool, depth: u8) {
    if depth == 8 { return; }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if root && CATEGORIES.iter().any(|category| name.eq_ignore_ascii_case(category)) { continue; }
            let mut children = Vec::new();
            read_folder(&path, &mut children, extra_shortcuts, false, depth + 1);
            if !children.is_empty() { merge_folder(rows, name, children); }
        } else if kind.is_file() && shortcut(&path, extra_shortcuts) {
            let label = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            push_item(rows, label, path);
        }
    }
}

fn shortcut(path: &Path, extra: bool) -> bool {
    path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("appref-ms")
            || extra && (ext.eq_ignore_ascii_case("rdp") || ext.eq_ignore_ascii_case("url"))
    })
}

fn push_item(rows: &mut Vec<Entry>, label: String, path: PathBuf) {
    if !rows.iter().any(|r| matches!(r, Entry::Item(name, _) if name.eq_ignore_ascii_case(&label))) {
        rows.push(Entry::Item(label, Action::Launch(path)));
    }
}

fn merge_folder(rows: &mut Vec<Entry>, name: String, incoming: Vec<Entry>) {
    if let Some(Entry::Folder(_, children)) = rows.iter_mut().find(|r| matches!(r, Entry::Folder(label, _) if label.eq_ignore_ascii_case(&name))) {
        for row in incoming {
            match row {
                Entry::Folder(name, children_rows) => merge_folder(children, name, children_rows),
                Entry::Item(label, Action::Launch(path)) => push_item(children, label, path),
                _ => unreachable!("shortcut folders only contain folders and launch targets"),
            }
        }
    } else {
        rows.push(Entry::Folder(name, incoming));
    }
}

fn sort(rows: &mut [Entry]) {
    rows.sort_by_cached_key(|row| (!matches!(row, Entry::Folder(..)), row.label().to_lowercase()));
    for row in rows {
        if let Entry::Folder(_, children) = row { sort(children); }
    }
}

#[cfg(test)]
#[test]
fn shared_folders_extend_user_folders_without_replacing_shortcuts() {
    let launch = |name: &str, path: &str| Entry::Item(name.into(), Action::Launch(PathBuf::from(path)));
    let mut rows = vec![Entry::Folder("Tools".into(), vec![launch("Editor", "user.lnk")])];
    merge_folder(&mut rows, "tools".into(), vec![launch("editor", "shared.lnk"), launch("Viewer", "viewer.lnk")]);
    let [Entry::Folder(_, items)] = rows.as_slice() else { panic!("expected one folder"); };
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[0], Entry::Item(_, Action::Launch(path)) if path == Path::new("user.lnk")));
    assert!(shortcut(Path::new("Server.RDP"), true));
    assert!(!shortcut(Path::new("Server.RDP"), false));
}
