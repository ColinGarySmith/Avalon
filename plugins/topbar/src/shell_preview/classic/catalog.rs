use super::*;
use std::path::Path;

pub(super) enum Action {
    Launch(PathBuf),
    OpenFolder(PathBuf),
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
            Self::Empty => t!("Нет ярлыков", "No shortcuts yet", tw: "尚無捷徑"),
        }
    }
}

pub(super) fn menu() -> Vec<Entry> {
    let root = winrust_common::avalon_start::folder();
    let mut rows = root.as_deref().map_or_else(Vec::new, |path| read_folder(path, 0));
    if let Some(path) = root {
        rows.push(Entry::Item(t!("Открыть папку ярлыков", "Open shortcuts folder", tw: "開啟捷徑資料夾").into(), Action::OpenFolder(path)));
    }
    use i18n::power::Action as Power;
    let power = [(1, Power::Sleep), (2, Power::Restart), (3, Power::ShutDown)]
        .into_iter().map(|(id, action)| Entry::Item(power_verb(id).into(), Action::Power(id, action))).collect();
    rows.extend([
        Entry::Item(t!("Этот компьютер", "This PC", ja: "PC", pt: "Este Computador", zh: "此电脑", es: "Este equipo", de: "Dieser PC", fr: "Ce PC", tr: "Bu Bilgisayar", tw: "本機", cs: "Tento počítač", ko: "내 PC", uk: "Цей ПК").into(), Action::ThisPc),
        Entry::Item(t!("Параметры", "Settings", ja: "設定", pt: "Configurações", zh: "设置", es: "Configuración", de: "Einstellungen", fr: "Paramètres", tr: "Ayarlar", tw: "設定", cs: "Nastavení", ko: "설정", uk: "Параметри").into(), Action::Launch(PathBuf::from("ms-settings:"))),
        Entry::Item(t!("Выполнить…", "Run…", ja: "ファイル名を指定して実行…", pt: "Executar…", zh: "运行…", es: "Ejecutar…", de: "Ausführen…", fr: "Exécuter…", tr: "Çalıştır…", tw: "執行…", cs: "Spustit…", ko: "실행…", uk: "Виконати…").into(), Action::Run),
        Entry::Item(t!("Поиск приложений…", "Search apps…", tw: "搜尋應用程式…").into(), Action::Search),
        Entry::Folder(t!("Питание", "Power", tw: "電源").into(), power),
    ]);
    rows
}

fn read_folder(dir: &Path, depth: u8) -> Vec<Entry> {
    let mut rows = Vec::new();
    if depth == 8 { return rows; }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue; };
        if kind.is_dir() {
            let mut children = read_folder(&path, depth + 1);
            if children.is_empty() { children.push(Entry::Empty); }
            rows.push(Entry::Folder(entry.file_name().to_string_lossy().into_owned(), children));
        } else if kind.is_file() && shortcut(&path) {
            let label = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            rows.push(Entry::Item(label, Action::Launch(path)));
        }
    }
    rows.sort_by_cached_key(|row| (!matches!(row, Entry::Folder(..)), row.label().to_lowercase()));
    rows
}

fn shortcut(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ["lnk", "appref-ms", "rdp", "url"].iter().any(|value| ext.eq_ignore_ascii_case(value)))
}

#[cfg(test)]
#[test]
fn shortcut_types_include_remote_desktop_and_internet_shortcuts() {
    assert!(shortcut(Path::new("Server.RDP")));
    assert!(shortcut(Path::new("Website.url")));
    assert!(shortcut(Path::new("Editor.lnk")));
    assert!(!shortcut(Path::new("Readme.txt")));
}
