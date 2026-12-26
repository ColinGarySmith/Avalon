use super::*;
use std::{io, os::windows::ffi::{OsStrExt, OsStringExt}, ffi::OsString};
use windows_sys::Win32::Storage::FileSystem::*;

pub(super) const FLAGS: [u32; 4] = [FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_NOT_CONTENT_INDEXED];

pub(super) fn name(path: &Path) -> String { path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned() }

fn destination(path: &Path, text: &str) -> io::Result<PathBuf> {
    let stem = text.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    if text.is_empty() || text.ends_with([' ', '.']) || text.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        || matches!(stem.as_str(), "CON" | "CONIN$" | "CONOUT$" | "PRN" | "AUX" | "NUL")
        || stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|n| {
            n.chars().count() == 1 && n.starts_with(['1','2','3','4','5','6','7','8','9','¹','²','³'])
        }) || text.encode_utf16().count() > 255 || path.file_name().is_none() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(path.with_file_name(text))
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // No replacement or cross-volume fallback. Native Unicode paths throughout.
    let ok = unsafe { MoveFileExW(jobs::long_path(from).as_ptr(), jobs::long_path(to).as_ptr(), 0) };
    if ok == 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

fn attributes(path: &Path, flags: u32) -> io::Result<()> {
    let bits = flags & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_ARCHIVE |
        FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED | FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_TEMPORARY);
    let ok = unsafe { SetFileAttributesW(jobs::long_path(path).as_ptr(), if bits == 0 { FILE_ATTRIBUTE_NORMAL } else { bits }) };
    if ok == 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

pub(super) fn save(path: &Path, old: &fs::Metadata, text: &str, mask: u32) -> io::Result<PathBuf> {
    let now = fs::symlink_metadata(path)?;
    if now.creation_time() != old.creation_time() || now.file_attributes() != old.file_attributes()
        || now.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || path.parent().is_none() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // A mask toggles only user-edited bits. Never send provider-owned attributes,
    // compression or the directory flag to SetFileAttributes as settable bits.
    let target = if name(path) == text { path.to_owned() } else { destination(path, text)? };
    let flags = now.file_attributes();
    let changed = mask & FLAGS.iter().copied().fold(0, |a,b| a | b);
    if changed != 0 { attributes(path, flags ^ changed)?; }
    if target.as_os_str() != path.as_os_str() {
        if let Err(err) = rename(path, &target) {
            if changed != 0 { attributes(path, flags)?; }
            return Err(err);
        }
    }
    Ok(target)
}

pub(super) fn exact(bytes: u64) -> String {
    let digits = bytes.to_string();
    let mut groups = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).rem_euclid(3) == 0 { groups.push(','); }
        groups.push(ch);
    }
    let unit = t!("байт", "bytes", ja: "バイト", pt: "bytes", zh: "字节", cs: "bajtů", es: "bytes", de: "Bytes", fr: "octets", tr: "bayt", tw: "位元組", ko: "바이트", uk: "байт");
    if bytes < 1024 { return format!("{groups} {unit}"); }
    format!("{}   ({groups} {unit})", size_text(bytes))
}

pub(super) fn totals(v: &scan::View) -> (String, String, String, String) {
    let a = &v.totals;
    let bytes = exact(a.bytes);
    let disk = if a.missing_disk > 0 { unavailable().to_owned() } else { exact(a.disk) };
    let files = t!("Файлы", "Files", ja: "ファイル", pt: "Arquivos", zh: "文件", cs: "Soubory", es: "Archivos", de: "Dateien", fr: "Fichiers", tr: "Dosyalar", tw: "檔案", ko: "파일", uk: "Файли");
    let dirs = t!("Папки", "Folders", ja: "フォルダー", pt: "Pastas", zh: "文件夹", cs: "Složky", es: "Carpetas", de: "Ordner", fr: "Dossiers", tr: "Klasörler", tw: "資料夾", ko: "폴더", uk: "Папки");
    let summary = format!("{files}  {}     {dirs}  {}", a.files, a.folders);
    let mut note = v.error.clone();
    if !v.finished { note = t!("Подсчёт…", "Calculating…", ja: "計算中…", pt: "Calculando…", zh: "正在计算…", cs: "Výpočet…", es: "Calculando…", de: "Berechnung…", fr: "Calcul…", tr: "Hesaplanıyor…", tw: "計算中…", ko: "계산 중…", uk: "Обчислення…").into(); }
    if a.unavailable + a.links > 0 {
        let partial = t!("Неполный итог", "Partial totals", ja: "一部の集計", pt: "Totais parciais", zh: "部分统计", cs: "Částečné součty", es: "Totales parciales", de: "Teilsummen", fr: "Totaux partiels", tr: "Kısmi toplam", tw: "部分統計", ko: "부분 합계", uk: "Неповні підсумки");
        if note.is_empty() { note = format!("{partial}   ·   {}  {}    ↗ {}", unavailable(), a.unavailable, a.links); }
    }
    (bytes, disk, summary, note)
}

pub(super) fn unavailable() -> &'static str {
    t!("Недоступно", "Unavailable", ja: "利用不可", pt: "Indisponível", zh: "不可用", cs: "Nedostupné", es: "No disponible", de: "Nicht verfügbar", fr: "Indisponible", tr: "Kullanılamıyor", tw: "無法使用", ko: "사용 불가", uk: "Недоступно")
}

pub(super) fn wide(path: &Path) -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() }

pub(super) fn text16(value: &[u16]) -> String {
    OsString::from_wide(value.split(|&c| c == 0).next().unwrap_or_default()).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_stay_in_the_parent() {
        let src = Path::new(r"C:\Work\old");
        for bad in ["", ".", "..", "file. ", r"..\other", "other/dir", "a:b", "NUL.txt", "COM1", "LPT³.dat"] {
            assert!(destination(src, bad).is_err());
        }
        assert_eq!(destination(src, "資料").unwrap(), PathBuf::from(r"C:\Work\資料"));
        assert!(exact(165482612064).contains("165,482,612,064"));
    }

    #[test]
    fn rename_keeps_contents_and_failed_rename_rolls_back_flag_edits() {
        let root = std::env::temp_dir().join(format!("Avalon-attrs-{:?}", windows::core::GUID::new().unwrap()));
        fs::create_dir(&root).unwrap();
        let file = root.join("one.txt");
        fs::write(&file, "abc").unwrap();
        fs::write(root.join("occupied"), "existing").unwrap();
        let m = fs::metadata(&file).unwrap();
        assert!(save(&file, &m, "occupied", FILE_ATTRIBUTE_HIDDEN).is_err());
        assert_eq!(fs::metadata(&file).unwrap().file_attributes(), m.file_attributes());
        let new = save(&file, &m, "改名.txt", FILE_ATTRIBUTE_HIDDEN).unwrap();
        assert_eq!(fs::read(&new).unwrap(), b"abc");
        assert_ne!(fs::metadata(&new).unwrap().file_attributes() & FILE_ATTRIBUTE_HIDDEN, 0);
        assert_eq!(fs::read(root.join("occupied")).unwrap(), b"existing");
        fs::remove_dir_all(root).unwrap();
    }
}
