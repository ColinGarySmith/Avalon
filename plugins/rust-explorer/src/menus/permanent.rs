use super::*;

pub(super) fn permanent_delete_label() -> &'static str {
    t!("Удалить безвозвратно", "Delete permanently", ja: "完全に削除", pt: "Excluir permanentemente", zh: "永久删除", cs: "Trvale odstranit", es: "Eliminar permanentemente", de: "Endgültig löschen", fr: "Supprimer définitivement", tr: "Kalıcı olarak sil", tw: "永久刪除", ko: "영구적으로 삭제", uk: "Видалити назавжди")
}

pub(super) fn can_erase(dir: &Path, paths: &[PathBuf]) -> bool {
    !paths.is_empty() && zipx::split_zip(dir).is_none() && paths.iter().all(|p| {
        p.is_absolute() && p.file_name().is_some()
            && !p.components().any(|c| c == std::path::Component::ParentDir)
    })
}

pub(crate) fn permanent_delete(h: HWND, dir: &Path, paths: &[PathBuf], allow_portable: bool) {
    let native = can_erase(dir, paths);
    let portable = allow_portable && !paths.is_empty() && paths.iter().all(sh::is_portable);
    if !native && !portable { return; }
    let title = t!("Удаление файлов", "Delete File", ja: "ファイルの削除", pt: "Excluir arquivo", zh: "删除文件", es: "Eliminar archivo", de: "Datei löschen", fr: "Supprimer le fichier", tr: "Dosyayı sil", tw: "刪除檔案", ko: "파일 삭제", uk: "Видалення файлу");
    let prompt = if paths.len() == 1 {
        let name = paths[0].file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        tf!("Вы действительно хотите безвозвратно удалить «{}»?", "Are you sure you want to permanently delete \"{}\"?", ja: "「{}」を完全に削除してもよろしいですか?", pt: "Tem certeza de que deseja excluir \"{}\" permanentemente?", zh: "确实要永久删除“{}”吗？", es: "¿Seguro que quieres eliminar \"{}\" de forma permanente?", de: "Möchten Sie \"{}\" wirklich endgültig löschen?", fr: "Voulez-vous vraiment supprimer définitivement « {} » ?", tr: "\"{}\" öğesini kalıcı olarak silmek istediğinizden emin misiniz?", tw: "確定要永久刪除「{}」嗎？", ko: "\"{}\"을(를) 영구적으로 삭제하시겠습니까?", uk: "Ви дійсно хочете назавжди видалити «{}»?", name)
    } else {
        tf!("Вы действительно хотите безвозвратно удалить эти элементы ({})?", "Are you sure you want to permanently delete these {} items?", ja: "これらの {} 個の項目を完全に削除してもよろしいですか?", pt: "Tem certeza de que deseja excluir estes {} itens permanentemente?", zh: "确定要永久删除这 {} 个项目吗？", es: "¿Seguro que quieres eliminar estos {} elementos de forma permanente?", de: "Möchten Sie diese {} Elemente wirklich endgültig löschen?", fr: "Voulez-vous vraiment supprimer définitivement ces {} éléments ?", tr: "Bu {} öğeyi kalıcı olarak silmek istediğinizden emin misiniz?", tw: "確定要永久刪除這 {} 個項目嗎？", ko: "이 {}개 항목을 영구적으로 삭제하시겠습니까?", uk: "Ви дійсно хочете назавжди видалити ці елементи ({})?", paths.len())
    };
    if !unsafe { ui::confirm::ask(h, title, &prompt) } { return; }
    if native {
        jobs::delete(h as isize, paths.to_vec());
    } else if matches!(sh::fileop(h, sh::Op::Erase, paths, &dir.to_path_buf()), sh::Outcome::Done) {
        record_unsupported();
        reload(h);
    }
}

#[test]
fn permanent_delete_only_offers_real_non_root_paths() {
    let folder = Path::new(r"C:\Fixtures");
    let file = folder.join("sample.txt");
    assert!(can_erase(folder, &[file]));
    for path in [r"C:\", r"\\server\share\", r"C:\Fixtures\..", "relative.txt"] {
        assert!(!can_erase(folder, &[PathBuf::from(path)]), "{path}");
    }
}
