//! One OS-managed elevation request for an explicitly approved batch. No window
//! owner: the worker may pump COM messages but must never disable the browser.
use super::*;
use std::path::Path;
use std::sync::{Arc, Mutex};
use crate::jobs::Progress;

pub(crate) fn commit(pairs: &[(PathBuf, PathBuf)], dest: &Path, job: Arc<Progress>, approved: &[crate::jobs::resolved::Item], receipts: &mut std::collections::HashSet<PathBuf>) -> Outcome {
    unsafe {
        if let Err(e) = OleInitialize(None) { return failed(e); }
        let run = || -> Result<Outcome> {
            let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let mut flags = FOF_SILENT | FOF_NOERRORUI | FOFX_EARLYFAILURE | FOFX_SHOWELEVATIONPROMPT | FOFX_NOCOPYHOOKS;
            let mut guard = std::collections::HashMap::new();
            for item in approved {
                if !item.dst.starts_with(dest) { return Err(E_INVALIDARG.into()); }
                item.validate_target().map_err(|_| ERROR_FILE_EXISTS.to_hresult())?;
                if matches!(item.choice, crate::jobs::resolved::Choice::Replace | crate::jobs::resolved::Choice::Skip) { flags |= FOF_NOCONFIRMATION; }
                guard.insert(item.dst.clone(), item.guard());
            }
            fo.SetOperationFlags(flags)?;
            for (temp, target) in pairs {
                let parent = target.parent().ok_or(E_INVALIDARG)?;
                if !guard.contains_key(target) || !parent.starts_with(dest) { return Err(E_INVALIDARG.into()); }
                let folder = fileop::item(&parent.to_path_buf())?;
                let name = HSTRING::from(target.file_name().ok_or(E_INVALIDARG)?);
                fo.CopyItem(&fileop::item(temp)?, &folder, &name, None)?;
            }
            for i in approved.iter().filter(|i| i.choice == crate::jobs::resolved::Choice::Skip) {
                fo.DeleteItem(&fileop::item(&i.dst)?, None)?;
            }
            let items = Arc::new(Mutex::new(Deleted::default()));
            let sink: IFileOperationProgressSink = FileSink { approval: Some(guard), items: items.clone(), job }.into();
            let cookie = fo.Advise(&sink)?;
            let result = fo.PerformOperations();
            let _ = fo.Unadvise(cookie);
            let status = finish(&fo, result);
            receipts.extend(items.lock().unwrap().deleted.iter().cloned());
            if let Some((hr, _)) = items.lock().unwrap().failure {
                return Ok(failed(hr.into()));
            }
            Ok(status)
        };
        let outcome = run().unwrap_or_else(failed);
        OleUninitialize();
        outcome
    }
}
