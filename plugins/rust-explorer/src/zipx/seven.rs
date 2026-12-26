//! Native 7z adapter. Listing reads archive metadata only. Extraction shares
//! the ZIP selection rules, so a drag keeps the chosen folder, not its parents.
use super::{read::safe_path, time::dos_ticks};
use sevenz_rust2::{ArchiveEntry, ArchiveReader, EntryDecision, Password};
use std::{fs::{self, File, FileTimes}, io::{self, Read, Write}, path::Path};

pub(super) fn matches(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z"))
}

fn open(path: &Path) -> Result<ArchiveReader<File>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    ArchiveReader::new_with_memory_limit(file, Password::empty(), 256 * 1024).map_err(|e| e.to_string())
}

fn name(e: &ArchiveEntry) -> String {
    let mut name = e.name.replace('\\', "/");
    if e.is_directory && !name.ends_with('/') { name.push('/'); }
    name
}

pub(super) fn list(path: &Path, mut add: impl FnMut(&str, u64, (u16, u16))) -> Result<(), String> {
    let reader = open(path)?;
    for e in &reader.archive().files {
        if e.is_anti_item { continue; }
        let stamp = if e.has_last_modified_date { dos_ticks(e.last_modified_date.into()) } else { (0, 0x21) };
        add(&name(e), e.size, stamp);
    }
    Ok(())
}

fn check(step: &mut impl FnMut(u64) -> bool, bytes: u64) -> io::Result<()> {
    if step(bytes) { Ok(()) } else { Err(io::Error::other("cancelled")) }
}

fn save(e: &ArchiveEntry, input: &mut dyn Read, path: &Path, buf: &mut [u8], step: &mut impl FnMut(u64) -> bool) -> io::Result<()> {
    if e.is_directory { return fs::create_dir_all(path); }
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    // Never turn link metadata into filesystem links or overwrite a sibling.
    let mut out = File::create_new(path)?;
    let mut remaining = e.size;
    while remaining != 0 {
        let amount = remaining.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..amount])?;
        out.write_all(&buf[..amount])?;
        remaining -= amount as u64;
        check(step, amount as u64)?;
    }
    if e.has_last_modified_date {
        let _ = out.set_times(FileTimes::new().set_modified(e.last_modified_date.into()));
    }
    Ok(())
}

pub(super) fn unpack(
    path: &Path, out: &Path, pick: impl Fn(&str) -> Option<String>,
    total: impl FnOnce(u64), mut step: impl FnMut(u64) -> bool,
) -> Result<(), String> {
    let mut reader = open(path)?;
    let mut bytes = 0u64;
    let mut wanted = std::collections::HashMap::new();
    for e in &reader.archive().files {
        if e.is_anti_item { continue; }
        let Some(relative) = pick(&name(e)) else { continue };
        let Some(target) = safe_path(out, &relative)? else { continue };
        bytes = bytes.checked_add(e.size).ok_or_else(|| io::ErrorKind::InvalidData.to_string())?;
        if wanted.insert(e.name.clone(), target).is_some() { return Err(io::ErrorKind::AlreadyExists.to_string()); }
    }
    // Skip independent blocks with no selected files. Only earlier streams
    // within a selected solid block are needed to reconstruct its dictionary.
    let arc = reader.archive();
    let map = &arc.stream_map;
    let mut needed = vec![false; arc.blocks.len()];
    for (e, block) in arc.files.iter().zip(&map.file_block_index) {
        if let Some(i) = block.filter(|_| wanted.contains_key(&e.name)) { needed[i] = true; }
    }
    let skip: std::collections::HashSet<_> = map.block_first_file_index.iter().zip(needed)
        .filter(|(_, needed)| !needed).filter_map(|(&first, _)| arc.files.get(first).map(|e| e.name.clone())).collect();
    total(bytes);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut buf = vec![0; 128 * 1024];
    reader.for_each_entries_with_decision(|e, input| {
        check(&mut step, 0)?;
        if wanted.is_empty() { return Ok(EntryDecision::Stop); }
        if skip.contains(&e.name) { return Ok(EntryDecision::SkipBlock); }
        if !e.is_anti_item {
            if let Some(target) = wanted.remove(&e.name) {
                save(e, input, &target, &mut buf, &mut step)?;
            } else {
                // A later member in a solid block depends on the earlier bytes.
                // Drain without creating siblings, checking Cancel on each chunk.
                while input.read(&mut buf)? != 0 { check(&mut step, 0)?; }
            }
        }
        Ok(EntryDecision::Continue)
    }).map_err(|e| e.to_string())?;
    if !wanted.is_empty() { return Err(io::ErrorKind::UnexpectedEof.to_string()); }
    Ok(())
}
