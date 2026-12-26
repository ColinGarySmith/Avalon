//! Replay from the end. Keep the unfinished suffix AND the inverse of work
//! already completed if a share drops, a permission is refused, or Esc is pressed.
use super::*;
use crate::jobs::walk::{JobProduct, spawn_for};
use std::sync::atomic::Ordering::Relaxed;
use winrust_common::t;

fn ensure(path: &Path, expected: &Mark, p: &Progress) -> io::Result<()> {
    if &version(path, p)? == expected { return Ok(()); }
    let message = t!("Путь изменился", "Path changed since the operation", ja: "操作後にパスが変更されました", pt: "O caminho mudou", zh: "路径已更改", cs: "Cesta byla změněna", es: "La ruta ha cambiado", de: "Pfad wurde geändert", fr: "Le chemin a changé", tr: "Yol değişti", tw: "路徑已變更", ko: "경로가 변경됨", uk: "Шлях змінено");
    Err(io::Error::other(format!("{message} — {}", path.display())))
}

impl Change {
    fn check(&self, p: &Progress) -> io::Result<()> {
        ensure(&self.path, &self.expected, p)?;
        if let Saved::File { path, mark, .. } = &self.prior { ensure(path, mark, p)?; }
        Ok(())
    }

    fn apply(&self, p: &Progress) -> io::Result<()> {
        let path = &self.path;
        match &self.prior {
            Saved::Folder => fs::create_dir(path),
            Saved::Missing if matches!(self.expected, Mark::Folder(_)) => fs::remove_dir(path),
            Saved::Missing => fs::remove_file(path),
            Saved::File { path: src, .. } => {
                let i = Item::restore(src, path, self.expected != Mark::Gone)?;
                self.check(p)?;
                if i.choice == Choice::Replace { i.replace(p) }
                else { super::super::batch::copy_new(src, path, fs::metadata(src)?.len(), p) }
            }
        }
    }
}

impl Journal {
    pub(crate) fn replay(&mut self, p: &Arc<Progress>) -> io::Result<()> {
        // Refuse a late edit or occupied source path before the first mutation.
        for step in &self.inverse.steps {
            // Interrupted recovery may already have reconstructed part of a moved
            // source. Do not discard its donor if that reconstruction was edited.
            ensure(&step.path, &step.expected, p)?;
        }
        for step in self.log.steps.iter().rev() {
            if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
            p.set_current(&step.path);
            step.check(p)?;
        }
        // Never send a recursive delete request for a folder that has gained
        // another child. Keep such directories, including their ancestors.
        let mut removable = std::collections::HashSet::new();
        let mut keep = std::collections::HashSet::new();
        for step in self.log.steps.iter().rev() {
            if !matches!(step.prior, Saved::Missing) { continue; }
            if matches!(step.expected, Mark::Folder(_)) {
                let mut owned = true;
                for child in fs::read_dir(&step.path)? {
                    if !removable.contains(&child?.path()) { owned = false; break; }
                }
                if !owned { keep.insert(step.path.clone()); continue; }
            }
            removable.insert(step.path.clone());
        }
        self.log.steps.retain(|s| !keep.contains(&s.path));
        p.total_files.store(self.log.steps.len() as u64, Relaxed);
        while let Some(step) = self.log.steps.last() {
            if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
            p.set_current(&step.path);
            if self.admin && step.path.starts_with(&self.root) {
                let n = self.log.steps.iter().rev().take_while(|entry| entry.path.starts_with(&self.root)).count();
                self.elevated(n, p)?;
                continue;
            }
            let prior = self.inverse.save(&step.path, &step.expected, p)?;
            step.check(p)?;
            if location(&step.path)? != step.parent { return Err(io::ErrorKind::InvalidData.into()); }
            match step.apply(p) {
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty && matches!(step.expected, Mark::Folder(_)) => {
                    // A later unrelated addition owns this directory now.
                    self.log.steps.pop();
                    continue;
                }
                Err(e) => return Err(io::Error::new(e.kind(), format!("{} — {e}", step.path.display()))),
                Ok(()) => {}
            }
            self.commit_inverse(prior, p)?;
        }
        std::mem::swap(&mut self.log, &mut self.inverse);
        self.inverse = Log::default();
        Ok(())
    }

    fn commit_inverse(&mut self, prior: Saved, p: &Progress) -> io::Result<()> {
        let path = self.log.steps.last().unwrap().path.clone();
        let expected = version(&path, &Progress::new(String::new()))?;
        let parent = self.log.steps.last().unwrap().parent.clone();
        self.inverse.steps.push(Change { path, parent, prior, expected });
        self.log.steps.pop();
        p.files.fetch_add(1, Relaxed);
        Ok(())
    }

    fn elevated(&mut self, count: usize, p: &Arc<Progress>) -> io::Result<()> {
        let mut before = Vec::new();
        let mut ops = Vec::new();
        for step in self.log.steps.iter().rev().take(count) {
            if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
            before.push(self.inverse.save(&step.path, &step.expected, p)?);
            let item = match &step.prior {
                Saved::Missing => Item::removal(&step.path)?,
                Saved::Folder => Item::restore(&self.root, &step.path, false)?,
                Saved::File { path, .. } => Item::restore(path, &step.path, step.expected != Mark::Gone)?,
            };
            step.check(p)?;
            if step.path.parent().is_some_and(Path::is_dir) && location(&step.path)? != step.parent {
                return Err(io::ErrorKind::InvalidData.into());
            }
            ops.push(item);
        }
        let mut receipts = std::collections::HashSet::new();
        let status = super::super::protected::restore(&self.root, &ops, p, &mut receipts)?;
        let mut committed = Vec::new();
        for (i, (op, prior)) in ops.into_iter().zip(before).enumerate() {
            let pos = self.log.steps.len() - 1 - i;
            let step = &self.log.steps[pos];
            if !receipts.contains(&op.dst) && status != crate::sh::Outcome::Done { continue; }
            let expected = version(&op.dst, &Progress::new(String::new()))?;
            let ok = match (&step.prior, &expected) {
                (Saved::Missing, Mark::Gone) | (Saved::Folder, Mark::Folder(_)) => true,
                (Saved::File { mark: Mark::File(_, _, _, _, a), .. }, Mark::File(_, _, _, _, b)) => a == b,
                _ => false,
            };
            if ok { committed.push((pos, Change { path: op.dst, parent: step.parent.clone(), prior, expected })); }
        }
        let done = committed.len();
        for (pos, change) in committed {
            self.log.steps.remove(pos);
            self.inverse.steps.push(change);
            p.files.fetch_add(1, Relaxed);
        }
        match status {
            crate::sh::Outcome::Done if done == count => Ok(()),
            crate::sh::Outcome::Cancelled => Err(io::ErrorKind::Interrupted.into()),
            crate::sh::Outcome::Failed(e) => Err(io::Error::other(e)),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

pub(crate) fn start(h: isize, history: History, redo: bool) -> bool {
    let label = if redo {
        t!("Повторить", "Redo", ja: "やり直す", pt: "Refazer", zh: "重做", cs: "Znovu", es: "Rehacer", de: "Wiederholen", fr: "Rétablir", tr: "Yinele", tw: "重做", ko: "다시 실행", uk: "Повторити")
    } else {
        t!("Отменить", "Undo", ja: "元に戻す", pt: "Desfazer", zh: "撤销", cs: "Zpět", es: "Deshacer", de: "Rückgängig", fr: "Annuler", tr: "Geri al", tw: "復原", ko: "실행 취소", uk: "Скасувати")
    };
    let dir = history.lock().unwrap_or_else(|e| e.into_inner()).root.clone();
    spawn_for(h, label.to_owned(), Some(dir), move |p| {
        let result = history.lock().unwrap_or_else(|e| e.into_inner()).replay(p);
        let success = result.is_ok();
        let error = result.err().filter(|e| e.kind() != io::ErrorKind::Interrupted).map(|e| e.to_string());
        Ok(JobProduct::Replay(UndoAction::Batch(history), redo, success, error))
    })
}
