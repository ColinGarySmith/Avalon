//! Preflight a tree off the UI thread. Directory merges are unions, never
//! recursive replacements. Resolve every conflict before starting the first write.
use super::{*, resolved::{Choice, Item}, walk::{JobProduct, spawn_for, free_name_beside}};
use std::{collections::{HashMap, HashSet}, fs, io, path::PathBuf};
use winrust_common::t;

pub(super) fn copy_new(src: &Path, dst: &Path, size: u64, p: &Progress) -> io::Result<()> {
    super::smb::transfer(src, dst, size, p).unwrap_or_else(|| volume::copy_file(src, dst, size, false, p))
}

pub(crate) struct Plan {
    pub dir: PathBuf,
    pub items: Vec<Item>,
    pub cut: Option<u32>,
    pub admin: bool,
}

fn inspect(paths: Vec<PathBuf>, dir: PathBuf, cut: Option<u32>, p: &Progress) -> io::Result<Plan> {
    if !can_fast_copy(&paths, &dir) { return Err(io::ErrorKind::InvalidInput.into()); }
    // Reject overlapping roots (including aliases) without an all-pairs comparison.
    let mut roots = HashSet::new();
    let mut nested = HashSet::new();
    for path in &paths {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        let path = fs::canonicalize(path)?;
        let key = |p: &Path| p.as_os_str().to_string_lossy().to_lowercase();
        if !roots.insert(key(&path)) { return Err(io::ErrorKind::AlreadyExists.into()); }
        nested.extend(path.ancestors().skip(1).map(key));
    }
    if !roots.is_disjoint(&nested) { return Err(io::ErrorKind::InvalidInput.into()); }
    let fast_rename = cut.is_some() && paths.len() == 1 && same_volume(&paths[0], &dir);
    // Do not walk the same tree twice through aliases.
    let mut stack: Vec<_> = paths.into_iter().map(|src| (src, dir.clone())).collect();
    let mut items = Vec::new();
    let mut names = HashSet::new();
    let mut checked = HashMap::new();
    let mut admin = false;
    while let Some((src, parent)) = stack.pop() {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        p.set_current(&src);
        let dst = parent.join(src.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        if !names.insert(dst.to_string_lossy().to_lowercase()) || is_itself(&src, &dst) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let exists = match dst.try_exists() {
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => false, // parent must be skipped or renamed
            result => result?,
        };
        let mut item = Item::new(&src, &parent, exists).ok_or_else(|| io::Error::new(
            io::ErrorKind::InvalidInput, format!("{} → {}", src.display(), dst.display())))?;
        item.admin = *checked.entry(parent.clone()).or_insert_with(|| parent.is_dir() && protected::needs_consent(&parent));
        if exists && !item.folder() && protected::locked_target(&dst) { item.admin = true; }
        admin |= item.admin;
        if item.folder() && !(fast_rename && !exists && parent == dir && !admin) {
            for entry in fs::read_dir(&src)? {
                stack.push((entry?.path(), dst.clone()));
            }
        }
        items.push(item);
    }
    Ok(Plan { dir, items, cut, admin })
}

impl Plan {
    pub fn next(&self) -> Option<usize> { self.items.iter().position(|x| x.choice == Choice::Ask) }

    pub fn choose(&mut self, index: usize, choice: Choice, all: bool) {
        let folder = self.items[index].folder();
        let mut exclude: Option<PathBuf> = None;
        for i in &mut self.items[index..] {
            if let Some(base) = &exclude {
                if i.src.starts_with(base) { continue; }
                exclude = None;
            }
            if i.choice != Choice::Ask || i.folder() != folder { continue; }
            if choice == Choice::Replace && !i.compatible() { continue; }
            i.choice = if folder && choice == Choice::Replace { Choice::Merge } else { choice };
            if folder && choice != Choice::Replace {
                exclude = Some(i.src.clone());
            }
            if !all { break; }
        }
        if folder && choice != Choice::Replace {
            let mut parent: Option<PathBuf> = None;
            for i in &mut self.items[index..] {
                if parent.as_ref().is_some_and(|s| i.src.starts_with(s)) {
                    if choice == Choice::Skip { i.choice = Choice::Skip; } else { i.clear_target(); }
                } else {
                    parent = (i.choice == choice && i.folder()).then(|| i.src.clone());
                }
            }
        }
        // A skipped protected subtree must not cause an elevation request.
        self.admin = self.items.iter().any(|i| i.admin && !matches!(i.choice, Choice::Skip | Choice::Merge));
    }

    fn resolve_names(&mut self) -> io::Result<()> {
        let mut used: HashMap<PathBuf, HashSet<String>> = HashMap::new();
        for i in &self.items {
            used.entry(i.dst.parent().unwrap().to_owned()).or_default().insert(i.dst.file_name().unwrap().to_string_lossy().to_lowercase());
        }
        let mut redirected: Option<(PathBuf, PathBuf)> = None;
        for i in &mut self.items {
            if let Some((base, other)) = &redirected {
                if let Ok(rel) = i.dst.strip_prefix(base) { i.dst = other.join(rel); continue; }
                redirected = None;
            }
            if i.choice == Choice::Both {
                let dir = i.dst.parent().unwrap();
                let alt = free_name_beside(dir, &i.dst.file_name().unwrap().to_string_lossy(), i.folder(), used.get_mut(dir).unwrap());
                if i.folder() { redirected = Some((i.dst.clone(), alt.clone())); }
                i.dst = alt;
                i.clear_target();
            }
            if i.choice == Choice::Ask { return Err(io::ErrorKind::InvalidInput.into()); }
        }
        Ok(())
    }

    fn rename_new(&self, p: &Progress, seq: u32) -> io::Result<JobProduct> {
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let mut moved = Vec::new();
        for i in &self.items {
            if !p.wait() { break; }
            p.set_current(&i.src);
            let result = i.validate_target().and_then(|_| {
                if !i.unchanged() { return Err(io::ErrorKind::InvalidData.into()); }
                // No replace, no cross-volume fallback. NTFS renames keep streams and ACLs.
                if unsafe { MoveFileExW(long_path(&i.src).as_ptr(), long_path(&i.dst).as_ptr(), 0) } == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
            if let Err(error) = result {
                if moved.is_empty() { return Err(error); }
                return Ok(JobProduct::Logged(crate::undo::UndoAction::Move(moved), Some(format!("{error} — {}", i.dst.display()))));
            }
            moved.push((i.src.clone(), i.dst.clone()));
        }
        Ok(if moved.len() == self.items.len() { JobProduct::Moved(crate::undo::UndoAction::Move(moved), seq) }
            else if moved.is_empty() { JobProduct::Declined } else { JobProduct::Undo(crate::undo::UndoAction::Move(moved)) })
    }

    fn run(mut self, p: &Arc<Progress>) -> io::Result<JobProduct> {
        self.resolve_names()?;
        let complete = !self.items.iter().any(|i| i.choice == Choice::Skip);
        self.items.retain(|i| i.choice != Choice::Skip);
        if self.items.is_empty() { return Ok(JobProduct::Declined); }
        for item in &self.items {
            if !p.wait() { return Ok(JobProduct::Declined); }
            if !item.unchanged() { return Err(io::ErrorKind::InvalidData.into()); }
            item.validate_target()?;
        }
        if let Some(seq) = self.cut.filter(|_| complete && !self.admin && self.items.iter().all(|i| {
            i.choice == Choice::Create && i.dst.parent() == Some(self.dir.as_path()) && same_volume(&i.src, &self.dir)
        })) {
            return self.rename_new(p, seq);
        }
        let mut log = super::journal::Journal::new(&self.dir, self.admin);
        if let Err(e) = log.prepare(&self.items, p) {
            if p.cancelled() { return Ok(JobProduct::Declined); }
            return Ok(JobProduct::ProtectedError(format!("{e} — {}", self.dir.display()), false));
        }
        let mut cut = None;
        let result = self.apply(p, complete, &mut log, &mut cut);
        let Some(action) = log.action() else { return result };
        Ok(match result {
            Ok(JobProduct::ProtectedError(msg, _)) => JobProduct::Logged(action, Some(msg)),
            Err(e) if !p.cancelled() => JobProduct::Logged(action, Some(format!("{e} — {}", self.dir.display()))),
            _ if p.cancelled() => JobProduct::Logged(action, None),
            _ => match cut {
                Some(seq) => JobProduct::Moved(action, seq),
                None => JobProduct::Undo(action),
            }
        })
    }

    fn apply(&self, p: &Arc<Progress>, complete: bool, log: &mut super::journal::Journal, cut: &mut Option<u32>) -> io::Result<JobProduct> {
        if self.admin {
            match protected::logged(&self.dir, &self.items, p, log)? {
                crate::sh::Outcome::Done => {}
                crate::sh::Outcome::Cancelled => {
                    p.cancel.store(true, Relaxed);
                    return Ok(if self.items.iter().any(|i| i.validate_target().is_err()) {
                        JobProduct::Invalidate
                    } else { JobProduct::Declined });
                }
                crate::sh::Outcome::Failed(msg) => return Err(io::Error::other(msg)),
            }
        } else {
            for i in &self.items {
                if !i.folder() { p.total_bytes.fetch_add(fs::metadata(&i.src)?.len(), Relaxed); }
            }
            p.total_files.store(self.items.len() as u64, Relaxed);
            for i in &self.items {
                if !p.wait() { return Ok(JobProduct::Invalidate); }
                p.set_current(&i.src);
                i.validate_target()?;
                if !i.unchanged() { return Err(io::ErrorKind::InvalidData.into()); }
                if i.choice == Choice::Replace { i.replace(p)?; }
                else if i.choice == Choice::Create {
                    if i.folder() { fs::create_dir(&i.dst)?; }
                    else { copy_new(&i.src, &i.dst, fs::metadata(&i.src)?.len(), p)?; }
                }
                log.written(i)?;
                p.files.fetch_add(1, Relaxed);
            }
        }
        if let Some(seq) = self.cut {
            if let Err(e) = super::verified_move::finish(&self.items, p, complete, log) {
                if p.cancelled() { return Ok(JobProduct::Invalidate); }
                let msg = t!("Копирование завершено, перемещение не завершено", "Copied, but the move was incomplete", ja: "コピー済み、移動は未完了", pt: "Copiado, mas a movimentação ficou incompleta", zh: "已复制，但移动未完成", cs: "Zkopírováno, přesun nedokončen", es: "Copia realizada, movimiento incompleto", de: "Kopiert, Verschieben unvollständig", fr: "Copie terminée, déplacement incomplet", tr: "Kopyalandı, taşıma tamamlanmadı", tw: "已複製，但移動未完成", ko: "복사 완료, 이동 미완료", uk: "Скопійовано, переміщення не завершено");
                return Ok(JobProduct::ProtectedError(format!("{msg} — {e}"), true));
            }
            if complete { *cut = Some(seq); }
        }
        Ok(JobProduct::None)
    }
}

pub(crate) fn plan(h: isize, paths: &[PathBuf], dir: &Path, cut: Option<u32>) -> bool {
    let dir = dir.to_owned();
    let paths = paths.to_vec();
    let label = t!("Проверка", "Checking", ja: "確認中", pt: "Verificando", zh: "正在检查", cs: "Kontrola", es: "Comprobando", de: "Prüfen", fr: "Vérification", tr: "Kontrol ediliyor", tw: "正在檢查", ko: "확인 중", uk: "Перевірка");
    spawn_for(h, label.to_owned(), Some(dir.clone()), move |p| {
        Ok(match inspect(paths, dir.clone(), cut, p) {
            Ok(batch) => JobProduct::Planned(Box::new(batch)),
            Err(_) if p.cancelled() => JobProduct::Declined,
            Err(e) => JobProduct::ProtectedError(format!("{} — {e}", dir.display()), false),
        })
    })
}

pub(crate) fn operation(moving: bool) -> &'static str {
    if moving {
        t!("Перемещение", "Moving", ja: "移動中", pt: "Movendo", zh: "正在移动", cs: "Přesouvání", es: "Moviendo", de: "Verschieben", fr: "Déplacement", tr: "Taşınıyor", tw: "正在移動", ko: "이동 중", uk: "Переміщення")
    } else {
        t!("Копирование", "Copying", ja: "コピー中", pt: "Copiando", zh: "正在复制", cs: "Kopírování", es: "Copiando", de: "Kopieren", fr: "Copie", tr: "Kopyalanıyor", tw: "正在複製", ko: "복사 중", uk: "Копіювання")
    }
}

pub(crate) fn submit(h: isize, batch: Plan) -> bool {
    let label = operation(batch.cut.is_some());
    let dir = batch.dir.clone();
    spawn_for(h, label.to_owned(), Some(dir.clone()), move |p| {
        Ok(match batch.run(p) {
            Ok(result) => result,
            Err(_) if p.cancelled() => JobProduct::Invalidate,
            Err(e) => JobProduct::ProtectedError(format!("{e} — {}", dir.display()), true),
        })
    })
}

#[cfg(test)]
mod tests;
