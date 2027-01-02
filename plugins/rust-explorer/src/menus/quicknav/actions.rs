#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::sh::cascade::{Session,Item,BRANCH};

#[derive(Default)]
pub(super) struct Context {
    shares: Vec<share::ShareEntry>,
    session: Option<Session>,
    loading: Option<mpsc::Receiver<Vec<Item>>>,
    root: bool,
}

pub(super) fn branch(id:u32) -> bool { id == column::SHARE || (BRANCH..0x80000000).contains(&id) }

pub(super) fn build(w: HWND,path:&Path,root:&Path) -> Body {
    let paths = &[path.to_owned()];
    let extra = extras(path.parent().unwrap_or(root),paths);
    let (mut rows,shares) = commands(paths,&extra);
    let mut divider = false;
    rows.retain_mut(|row| {
        if row.id==0 { divider=true; return false; }
        if row.id == MENU_MORE { return false; }
        row.divider = std::mem::take(&mut divider);
        true
    });
    let pin = rows.iter().any(|r| r.id==MENU_PIN);
    for (id,label) in extra {
        if rows.iter().any(|r| r.id==id) { continue; }
        rows.push(Command {id,label:label.into(),glyph:"",divider:std::mem::take(&mut divider)});
    }
    let shift = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0 };
    let session = Session::open(w as usize,path.to_owned(),pin,shift);
    let loading = session.as_ref().map(|s| s.rows(0));
    Body::Actions(rows, Context {shares,session,loading,root:true})
}

impl Context {
    pub fn expand(&self,id:u32) -> Body {
        if id==column::SHARE {
            let rows = self.shares.iter().map(|e| Command {
                id:e.id,label:e.label.clone(),glyph:e.glyph,divider:e.sep_before
            }).collect();
            return Body::Actions(rows,Self {shares:self.shares.clone(),..Default::default()});
        }
        let loading = self.session.as_ref().map(|s| s.rows((id-BRANCH) as usize));
        Body::Actions(vec![], Self {session:self.session.clone(),loading,..Default::default()})
    }

    pub unsafe fn execute(self,h:HWND,dir:&Path,file:&Path,id:u32,pt:POINT) {
        let paths = &[file.to_owned()];
        if id == MENU_RENAME {
            if jobs::busy() { return; }
            // The inline editor belongs to the native list. Bind it to the exact
            // parent and file, never to the highlighted ancestor of this cascade.
            if !ST.with_borrow(|s| s.dir == dir) { load(h,dir.to_owned()); }
            if ST.with_borrow(|s| s.dir == dir) {
                rename_new(file.file_name().and_then(|n| n.to_str()).map(str::to_owned));
            }
        } else if id<0x8000 {
            if jobs::busy() { return; }
            if self.session.is_some_and(|s| s.run(id,h as usize,pt.x,pt.y)) {
                dispatch(h,dir,paths,Ok(sh::MenuChoice::Shell{mutates:true}));
            }
        } else if share::is_share_id(id) {
            share::execute(h,id,&self.shares,paths);
        } else {
            column::invoke(h,dir,paths,id,self.shares,pt);
        }
    }
}

fn equivalent(verb:&str) -> u32 {
    match verb {
        "open"=>MENU_OPEN, "openas"|"openwith"=>MENU_OPEN_WITH, "copy"=>MENU_COPY,
        "cut"=>MENU_CUT, "copyaspath"=>MENU_COPY_PATH, "delete"=>MENU_DELETE,
        "properties"=>MENU_PROPERTIES, "runas"=>MENU_RUNAS, "edit"=>MENU_EDIT,
        "share"|"modernshare"=>column::SHARE, _=>0,
    }
}

fn merge(rows:&mut Vec<Command>,items:Vec<Item>,root:bool) {
    let mut divider = !rows.is_empty();
    for item in items {
        divider |= item.divider;
        let native = equivalent(&item.verb);
        let label = item.text.trim_end_matches(['.','…']);
        if root && (item.verb=="rename" || rows.iter().any(|r| r.id==native ||
            r.label.trim_end_matches(['.','…']).eq_ignore_ascii_case(label))) { continue; }
        rows.push(Command {id:item.id,glyph:"",label:item.text,divider:std::mem::take(&mut divider)});
    }
}

pub(super) fn receive(nav:&mut Nav) {
    for col in &mut nav.cols {
        let Body::Actions(rows,ctx) = &mut col.body else { continue };
        let Some(rx) = &ctx.loading else { continue };
        match rx.try_recv() {
            Ok(items) => merge(rows,items,ctx.root),
            Err(mpsc::TryRecvError::Empty) => continue,
            Err(_) => {}
        }
        ctx.loading = None;
        if rows.is_empty() { col.body = Body::Notice(t!("Нет доступных команд","No available commands", tw: "沒有可用的命令").into()); }
    }
}

#[test]
fn extension_commands_keep_their_original_ids_and_avoid_duplicate_copy() {
    let mut rows = vec![Command{id:MENU_COPY,label:"Copy".into(),glyph:"",divider:false}];
    let item = |id,text:&str,verb:&str| Item{id,text:text.into(),verb:verb.into(),divider:false};
    merge(&mut rows,vec![item(4,"Copy","copy"),item(7,"Print","print"),item(BRANCH+1,"7-Zip","")],true);
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(),[MENU_COPY,7,BRANCH+1]);
    assert!(branch(rows[2].id));
    assert!(!branch(MENU_COPY));
}
