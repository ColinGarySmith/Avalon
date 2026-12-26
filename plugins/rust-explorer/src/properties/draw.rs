use super::*;
use windows_sys::Win32::Storage::FileSystem::*;
use labels as l;

fn value_line(v: &scan::View, tab: usize) -> (Vec<(String,String)>,String) {
    let (size, disk, contains, note) = model::totals(v);
    let mut rows = Vec::new();
    let mut push = |key: &str, val: String| rows.push((key.to_owned(), val));
    if let Some((total, free)) = v.capacity {
        push(l::capacity(), model::exact(total));
        push(l::used(), model::exact(total.saturating_sub(free)));
        push(l::free(), model::exact(free));
    } else {
        push(l::size(), size);
        push(l::disk(), disk);
        if v.meta.as_ref().is_none_or(fs::Metadata::is_dir) { push(l::contains(), contains); }
    }
    if let Some(meta) = &v.meta {
        if tab == 5 {
            let bits = meta.file_attributes();
            push("Win32", format!("0x{bits:08X}"));
            for (mask, text) in [(FILE_ATTRIBUTE_COMPRESSED, "COMPRESSED"), (FILE_ATTRIBUTE_ENCRYPTED, "EFS"),
                (FILE_ATTRIBUTE_SPARSE_FILE,"SPARSE"),(FILE_ATTRIBUTE_OFFLINE,"OFFLINE"),
                (FILE_ATTRIBUTE_SYSTEM,"SYSTEM"), (FILE_ATTRIBUTE_REPARSE_POINT,"REPARSE")] {
                if bits & mask != 0 { push(text,"✓".into()); }
            }
        } else {
            push(l::created(), date_text(meta.creation_time()));
            push(l::modified(), date_text(meta.last_write_time()));
            push(l::accessed(), date_text(meta.last_access_time()));
        }
    }
    (rows, note)
}

fn tabs(i: usize) -> &'static str {
    [l::general(), l::sharing(), l::security(), l::versions(), l::custom(), l::advanced()][i]
}

impl Sheet {
    fn values(&self) -> (Vec<(String,String)>, String) {
        let tab = self.tab.get();
        let path = self.path();
        let multi = self.paths.borrow().len() > 1;
        if tab == 4 {
            return (vec![(l::folder().into(), model::name(&path)), (l::location().into(), path.display().to_string())],String::new());
        }
        if matches!(tab, 1..=3) || (tab == 5 && multi) {
            let mut rows = self.extras.borrow().clone();
            if tab == 3 {
                let total = rows.len();
                rows.insert(0, (l::history().into(), if total == 0 { l::empty().into() } else { format!("{total}  ·  {}", l::modified()) }));
            }
            if rows.is_empty() {
                rows.push((tabs(tab).into(), if self.active.get() { "…".into() } else { l::empty().into() }));
            }
            return (rows, String::new());
        }
        let work = self.work.borrow();
        let v = work.view.lock().unwrap();
        if v.finished && v.meta.is_none() && !multi { return (Vec::new(), v.error.clone()); }
        let mut rows = Vec::new();
        if !multi {
            let kind = if path.parent().is_none() { path.display().to_string() }
                else { v.meta.as_ref().map_or_else(|| "…".to_owned(), |meta| if meta.is_dir() || path.extension().is_some() { type_text(&model::name(&path), meta.is_dir()) } else { l::file().into() }) };
            rows.push((l::kind().into(), kind));
        } else { rows.push((l::items().into(), self.paths.borrow().len().to_string())); }
        let location = path.parent().filter(|parent| self.paths.borrow().iter().all(|i| i.parent() == Some(parent)));
        rows.push((l::location().into(), location.map_or_else(|| "—".into(), |p| p.display().to_string())));
        let (fields, note) = value_line(&v, tab);
        rows.extend(fields);
        (rows,note)
    }

    pub(super) fn summary(&self) -> String {
        let mut lines = self.paths.borrow().iter().map(|p| format!("{}\t{}",l::path(),p.display())).collect::<Vec<_>>();
        let (data,note) = self.values();
        for (k,v) in data { lines.push(format!("{k}\t{v}")); }
        if let Some(meta) = self.meta() { lines.push(format!("{} 0x{:08X}", l::flags(),meta.file_attributes())); }
        if !note.is_empty() { lines.push(note); }
        lines.join("\r\n")
    }

    unsafe fn draw_control(&self, dc: HDC, a: Action, label: &str, focus: bool) {
        let sc = |n| self.px(n);
        let r = self.area(a);
        let p = pal();
        let active = self.key.get() == Some(a) && focus;
        let selected = a == Action::Page(self.tab.get());
        let disabled = (a == Action::Apply && !self.dirty()) || (a == Action::Refresh && self.dirty()) || self.waiting.borrow().is_some();
        let accent = selected || active || a == Action::Ok;
        let colour = if disabled { p.dim } else if accent { p.accent } else { p.text };
        let base = if matches!(a, Action::Page(_) | Action::Close) { ui::look::roles().toolbar } else { ui::pill() };
        let hovered = self.hot.get() == Some(a) && !disabled;
        let shade = if self.pressed.get() == Some(a) || selected { p.active } else if hovered || active { p.hover } else { base };
        if let Action::Attribute(i) = a {
            let bits = self.meta().map_or(0, |m| m.file_attributes()) ^ self.changed.get();
            let yes = bits & model::FLAGS[i] != 0;
            let left = r.left + sc(2);
            let top = r.top + sc(6);
            if hovered { ui::fill(dc,r,p.hover,0); }
            ui::fill(dc,rc(left,top,left+sc(12),top+sc(12)),if active || yes { p.accent } else { p.line },0);
            ui::fill(dc,rc(left+1,top+1,left+sc(12)-1,top+sc(12)-1),p.bg,0);
            if yes { ui::fill(dc,rc(left+sc(3),top+sc(3),left+sc(9),top+sc(9)),p.accent,0); }
            ui::text(dc,label,rc(r.left+sc(21),r.top,r.right,r.bottom),colour,0);
        } else {
            ui::fill(dc, r, shade, 0);
            if selected || active || a == Action::Ok {
                ui::fill(dc,rc(r.left,r.bottom-sc(2),r.right,r.bottom),p.accent,0);
            }
            ui::text(dc,label,r,colour,DT_CENTER);
        }
    }

    pub(super) unsafe fn paint(&self, h: HWND) {
        let sc = |n| self.px(n);
        let mut ps = PAINTSTRUCT::default();
        let canvas = BeginPaint(h, &mut ps);
        let dc = CreateCompatibleDC(canvas);
        let old = SelectObject(dc, self.buffer.get() as _);
        let prev = SelectObject(dc, self.font.get() as _);
        SetBkMode(dc, TRANSPARENT as i32);
        let (p, theme) = (pal(), ui::look::roles());
        let rect = |a,b,c,d| rc(sc(a), sc(b), sc(c), sc(d));
        let focus = GetFocus() == h;
        let control = |a, text: &str| self.draw_control(dc,a,text,focus);
        let line = |y| ui::fill(dc, rc(sc(15),sc(y),sc(WIDTH-15),sc(y)+1),p.line,0);
        ui::fill(dc, rect(0,0,WIDTH,HEIGHT),p.line,0);
        ui::fill(dc, rc(1,1,sc(WIDTH)-1,sc(HEIGHT)-1),p.bg,0);
        ui::fill(dc, rc(1,1,sc(WIDTH)-1,sc(30)),theme.title,0);
        ui::fill(dc, rc(1,sc(30),sc(WIDTH)-1,sc(58)),theme.toolbar,0);
        ui::text(dc, &caption(&self.paths.borrow()),rect(12,0,WIDTH-38,30),p.text,0);
        control(Action::Close,"×");
        for n in self.tabs() { control(Action::Page(n), tabs(n)); }
        if self.icon.get() >= 0 && self.paths.borrow().len() == 1 {
            details::snapshot::paint_icon(dc, self.icon.get(), sc(18),sc(71),sc(34));
        } else {
            ui::text(dc,"\u{25A4}",rect(17,71,52,105),p.accent,DT_CENTER);
        }
        if self.tab.get() == 0 && self.editable() {
            let r = self.area(Action::Name);
            ui::fill(dc,r,if GetFocus()==self.edit { p.accent } else { p.line },0);
            ui::fill(dc,rc(r.left+1,r.top+1,r.right-1,r.bottom-1),ui::pill(),0);
        } else {
            let title = self.paths.borrow();
            let name = if title.len() == 1 { model::name(&title[0]) } else { format!("{} {}", title.len(), l::items()) };
            ui::text(dc, &name, self.area(Action::Name), p.text,0);
        }
        line(115);
        let (values, note) = self.values();
        let general = self.tab.get() == 0;
        let date_row = if self.meta().is_some_and(|m| m.is_file()) && self.path().parent().is_some() { 4 } else { 5 };
        let skip = if general { 0 } else { self.scroll.get() };
        for (n,(k,v)) in values.iter().skip(skip).take(9).enumerate() {
            let top = 121 + 23 * n as i32 + if general { (n>=2) as i32 * 12 + (n>=date_row) as i32 * 12 } else { 0 };
            ui::text(dc,k,rect(17,top,128,top+23),p.dim,0);
            ui::text(dc,v,rect(132,top,WIDTH-17,top+23),p.text,DT_PATH_ELLIPSIS);
        }
        if general {
            line(172);
            if values.len() > date_row { line(138 + 23 * date_row as i32); }
            if self.meta().is_some() && self.paths.borrow().len() == 1 && self.path().parent().is_some() {
                line(333);
                ui::text(dc,l::flags(),rect(17,338,125,361),p.dim,0);
                control(Action::Attribute(0),l::ro());
                control(Action::Attribute(1),l::hidden());
                control(Action::Extra, l::advanced());
            }
        } else if self.tab.get() == 5 && self.paths.borrow().len() == 1 {
            control(Action::Attribute(2),l::archive());
            control(Action::Attribute(3),l::noindex());
            control(Action::Extra,l::general());
        } else if self.tab.get() == 4 {
            if let Some(action) = self.pin.get() { control(Action::Pin, action.label()); }
        } else if values.len() > 9 {
            ui::text(dc,&format!("{}–{} / {}",skip+1,(skip+9).min(values.len()),values.len()), rect(17,339,378,367),p.dim,0);
            if skip > 0 { control(Action::Prev,"↑"); }
            if skip+9 < values.len() { control(Action::Next,"↓"); }
        }
        let note = if !self.error.borrow().is_empty() { self.error.borrow().clone() }
            else if self.waiting.borrow().is_some() { "…".to_string() }
            else if note.is_empty() && self.editable() && self.meta().is_some_and(|m| m.is_dir()) && matches!(self.tab.get(),0|5) { l::only().to_owned() }
            else { note };
        ui::text(dc,&note,rect(17,368,WIDTH-17,392),if self.error.borrow().is_empty(){p.dim}else{p.accent},0);
        line(394);
        control(Action::Copy,l::copy());
        control(Action::Refresh,"↻");
        control(Action::Ok,l::ok());
        control(Action::Cancel,l::cancel());
        control(Action::Apply,l::apply());
        BitBlt(canvas, 0,0,sc(WIDTH),sc(HEIGHT),dc,0,0,SRCCOPY);
        SelectObject(dc, prev);
        SelectObject(dc, old);
        DeleteDC(dc);
        EndPaint(h, &ps);
    }
}
