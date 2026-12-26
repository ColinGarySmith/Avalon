//! Extra pages are read on demand. No permission writes, remote share discovery,
//! or calls into Explorer's property page handlers.
use super::*;
use std::{io, sync::Arc};
use windows_sys::Win32::{Security::*, Security::Authorization::*, Storage::FileSystem::*};

type Rows = Vec<(String, String)>;

fn account(sid: PSID) -> String {
    if sid.is_null() { return "—".into(); }
    let mut user = [0; 512];
    let mut domain = [0; 512];
    let (mut a, mut b, mut kind) = (512, 512, 0);
    unsafe {
        if LookupAccountSidW(ptr::null(), sid, user.as_mut_ptr(), &mut a, domain.as_mut_ptr(), &mut b, &mut kind) != 0 {
            let ns = model::text16(&domain);
            let user = model::text16(&user);
            return if ns.is_empty() { user } else { format!("{ns}\\{user}") };
        }
        let mut literal = ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut literal) != 0 {
            let s = wide_text(literal);
            LocalFree(literal.cast());
            return s;
        }
    }
    model::unavailable().into()
}

unsafe fn wide_text(p: *const u16) -> String {
    if p.is_null() { return String::new(); }
    let mut len = 0;
    while *p.add(len) != 0 { len += 1; }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

fn security(path: &Path) -> io::Result<Rows> {
    let mut rows = Vec::new();
    let (mut owner, mut group, mut acl, mut sd) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    unsafe {
        let code = GetNamedSecurityInfoW(jobs::long_path(path).as_ptr(), SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner, &mut group, &mut acl, ptr::null_mut(), &mut sd);
        if code != 0 { return Err(io::Error::from_raw_os_error(code as i32)); }
        let label = t!("Владелец", "Owner", ja: "所有者", pt: "Proprietário", zh: "所有者", cs: "Vlastník", es: "Propietario", de: "Besitzer", fr: "Propriétaire", tr: "Sahip", tw: "擁有者", ko: "소유자", uk: "Власник");
        let group_label = t!("Группа", "Group", ja: "グループ", pt: "Grupo", zh: "组", cs: "Skupina", es: "Grupo", de: "Gruppe", fr: "Groupe", tr: "Grup", tw: "群組", ko: "그룹", uk: "Група");
        rows.push((label.into(), account(owner)));
        rows.push((group_label.into(), account(group)));
        if acl.is_null() { rows.push(("DACL".into(), "NULL".into())); }
        else {
            rows.push(("DACL".into(), format!("{}  ·  R / W / X / D", (*acl).AceCount)));
            for n in 0..(*acl).AceCount {
                let mut data = ptr::null_mut();
                if GetAce(acl, n as u32, &mut data) == 0 { break; }
                let ace = &*data.cast::<ACCESS_ALLOWED_ACE>();
                if !matches!(ace.Header.AceType, 0 | 1) {
                    rows.push((format!("ACE {n}"), format!("0x{:02X}", ace.Header.AceType)));
                    continue;
                }
                let mask = ace.Mask;
                let bits = [(1,"R"),(2,"W"),(32,"X"),(0x10000,"D")].iter()
                    .filter_map(|(bit, name)| (mask & bit != 0).then_some(*name)).collect::<String>();
                let sign = if ace.Header.AceType == 0 { "+" } else { "−" };
                let who = account(ptr::addr_of!(ace.SidStart).cast_mut().cast());
                rows.push((format!("{sign} {bits}  {mask:08X}"), who));
            }
        }
        LocalFree(sd);
    }
    Ok(rows)
}

fn sharing(path: &Path) -> io::Result<Rows> {
    use windows_sys::Win32::NetworkManagement::{NetManagement::NetApiBufferFree, WNet::WNetGetConnectionW};
    let mut rows = Vec::new();
    let location = path.display().to_string();
    if location.starts_with(r"\\") { return Ok(vec![("UNC".into(), location)]); }
    let Some(root) = path.ancestors().last() else { return Ok(rows) };
    if unsafe { GetDriveTypeW(model::wide(root).as_ptr()) } == 4 {
        let mut buf = vec![0; 32768];
        let mut len = buf.len() as u32;
        let drive = location.get(..2).ok_or(io::ErrorKind::InvalidInput)?;
        let code = unsafe { WNetGetConnectionW(w(drive).as_ptr(), buf.as_mut_ptr(), &mut len) };
        if code != 0 { return Err(io::Error::from_raw_os_error(code as i32)); }
        let full = PathBuf::from(model::text16(&buf)).join(path.strip_prefix(root).unwrap());
        return Ok(vec![("UNC".into(), full.display().to_string())]);
    }
    let mut cursor = 0;
    let host = env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into());
    loop {
        let (mut buf, mut count, mut total) = (ptr::null_mut(), 0, 0);
        let code = unsafe { NetShareEnum(ptr::null(), 2, &mut buf, u32::MAX, &mut count, &mut total, &mut cursor) };
        if code != 0 && code != ERROR_MORE_DATA { return Err(io::Error::from_raw_os_error(code as i32)); }
        if !buf.is_null() { unsafe {
            for i in 0..count {
                let share = &*buf.cast::<SHARE_INFO_2>().add(i as usize);
                if share.shi2_type & STYPE_MASK != STYPE_DISKTREE || share.shi2_path.is_null() { continue; }
                let base = PathBuf::from(wide_text(share.shi2_path));
                if let Ok(rest) = path.strip_prefix(&base) {
                    let key = wide_text(share.shi2_netname);
                    let unc = PathBuf::from(format!(r"\\{host}\{key}")).join(rest);
                    rows.push((key, unc.display().to_string()));
                }
            }
            NetApiBufferFree(buf.cast());
        } }
        if code != ERROR_MORE_DATA || count == 0 { break; }
    }
    Ok(rows)
}

pub(super) fn fetch(work: Arc<scan::Work>, tab: usize, path: PathBuf) {
    std::thread::spawn(move || {
        let result = if tab == 1 { sharing(&path) } else { security(&path) };
        if !work.stop.load(Relaxed) {
            work.view.lock().unwrap().extra.insert(tab, result.unwrap_or_else(|e| vec![(model::unavailable().into(), e.to_string())]));
        }
    });
}
