//! One session history entry per reviewed batch. Existing merge directories
//! are never saved as whole trees. Only writes and removals that succeeded count.
use super::{Progress, resolved::{Choice, Item}, protected::Stage};
use std::{fs, io, path::{Path, PathBuf}, sync::{Arc, Mutex}, os::windows::fs::{MetadataExt, OpenOptionsExt}};
use sha2::{Digest, Sha256};
use crate::undo::UndoAction;
mod replay;
pub(crate) use replay::start;

pub(crate) type History = Arc<Mutex<Journal>>;

#[derive(Clone, PartialEq)]
enum Mark {
    Gone,
    Folder(u64),
    File(u64, u64, u64, u32, [u8; 32]),
}

fn version(path: &Path, p: &Progress) -> io::Result<Mark> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Mark::Gone),
        Err(e) => return Err(e),
    };
    if m.file_attributes() & 0x400 != 0 { return Err(io::ErrorKind::InvalidInput.into()); }
    if m.is_dir() { return Ok(Mark::Folder(m.creation_time())); }
    use std::io::Read;
    let mut f = fs::OpenOptions::new().read(true).share_mode(1).custom_flags(0x00200000).open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        hash.update(&buf[..n]);
    }
    let end = f.metadata()?;
    if end.last_write_time() != m.last_write_time() || end.len() != m.len() || end.creation_time() != m.creation_time() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Mark::File(m.creation_time(), m.last_write_time(), m.len(), m.file_attributes(), hash.finalize().into()))
}

#[derive(Clone)]
enum Saved {
    Missing,
    Folder,
    File { path: PathBuf, mark: Mark, _store: Option<Arc<Stage>> },
}

fn location(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path.parent().ok_or(io::ErrorKind::InvalidInput)?)
}

struct Change {
    path: PathBuf,
    parent: PathBuf,
    prior: Saved,
    expected: Mark,
}

#[derive(Default)]
struct Log {
    steps: Vec<Change>,
    storage: Option<Arc<Stage>>,
    seq: u64,
}

impl Log {
    fn save(&mut self, src: &Path, mark: &Mark, p: &Progress) -> io::Result<Saved> {
        match mark {
            Mark::Gone => Ok(Saved::Missing),
            Mark::Folder(_) => Ok(Saved::Folder),
            Mark::File(_, _, size, _, hash) => {
                if self.storage.is_none() { self.storage = Some(Arc::new(Stage::new()?)); }
                let store = self.storage.as_ref().unwrap();
                self.seq += 1;
                let path = store.root.join(format!("{}.bak", self.seq));
                super::volume::copy_file(src, &path, *size, false, p)?;
                let saved = version(&path, p)?;
                if !matches!(&saved, Mark::File(_, _, _, _, digest) if digest == hash) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Ok(Saved::File { path, mark: saved, _store: Some(store.clone()) })
            }
        }
    }
}

pub(crate) struct Journal {
    root: PathBuf,
    admin: bool,
    log: Log,
    inverse: Log,
    // An overwrite must have a recoverable original before any writes start.
    pending: std::collections::HashMap<PathBuf, Saved>,
    donors: std::collections::HashMap<PathBuf, usize>,
}

impl Journal {
    pub(super) fn new(dir: &Path, admin: bool) -> Self {
        Self { root: dir.to_owned(), admin, log: Log::default(), inverse: Log::default(), pending: Default::default(), donors: Default::default() }
    }

    pub(super) fn prepare(&mut self, items: &[Item], p: &Progress) -> io::Result<()> {
        for i in items.iter().filter(|i| i.choice == Choice::Replace) {
            if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
            p.set_current(&i.dst);
            i.validate_target()?;
            let prior = version(&i.dst, p)?;
            let saved = self.log.save(&i.dst, &prior, p)?;
            i.validate_target()?;
            self.pending.insert(i.dst.clone(), saved);
        }
        // Backup traffic is not part of the transfer total.
        p.bytes.store(0, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    pub(super) fn written(&mut self, item: &Item) -> io::Result<()> {
        if item.choice == Choice::Merge { return Ok(()); }
        // Once a write commits, finish recording it even if Cancel arrived meanwhile.
        let expected = version(&item.dst, &Progress::new(String::new()))?;
        if matches!(expected, Mark::Gone) { return Err(io::ErrorKind::NotFound.into()); }
        let prior = self.pending.remove(&item.dst).unwrap_or(Saved::Missing);
        self.donors.insert(item.dst.clone(), self.log.steps.len());
        self.log.steps.push(Change { parent: location(&item.dst)?, path: item.dst.clone(), prior, expected });
        Ok(())
    }

    pub(super) fn removed(&mut self, item: &Item) -> io::Result<()> {
        let prior = if item.folder() { Saved::Folder } else {
            // The already verified destination is also the recovery copy. Its
            // identity and bytes are checked before the first rollback write.
            let index = *self.donors.get(&item.dst).ok_or(io::ErrorKind::NotFound)?;
            let mark = self.log.steps[index].expected.clone();
            Saved::File { path: item.dst.clone(), mark, _store: None }
        };
        self.log.steps.push(Change { parent: location(&item.src)?, path: item.src.clone(), prior, expected: Mark::Gone });
        Ok(())
    }

    pub(crate) fn previous(&self, path: &Path, out: &mut Vec<(u64, u64)>) {
        for step in &self.log.steps {
            if (step.path == path || step.path.starts_with(path)) && step.path.starts_with(&self.root) {
                if let Saved::File { mark: Mark::File(_, modified, bytes, _, _), _store: Some(_), .. } = &step.prior {
                    out.push((*modified, *bytes));
                }
            }
        }
    }

    pub(super) fn action(mut self) -> Option<UndoAction> {
        self.pending.clear();
        self.donors = Default::default();
        (!self.log.steps.is_empty()).then(|| UndoAction::Batch(Arc::new(Mutex::new(self))))
    }
}

pub(super) fn rollback_hint() -> &'static str {
    winrust_common::t!("Отменить выполненные изменения", "Undo completed changes", ja: "完了した変更を元に戻す", pt: "Desfazer alterações concluídas", zh: "撤销已完成的更改", cs: "Vrátit provedené změny", es: "Deshacer los cambios realizados", de: "Abgeschlossene Änderungen rückgängig machen", fr: "Annuler les modifications effectuées", tr: "Tamamlanan değişiklikleri geri al", tw: "復原已完成的變更", ko: "완료된 변경 사항 실행 취소", uk: "Скасувати виконані зміни")
}
