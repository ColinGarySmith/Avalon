#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

fn slots(width: i32, count: usize, preferred: i32, minimum: i32) -> (usize,i32,i32) {
    // Keep a parent reachable in a split pane instead of letting a saved
    // wide preference consume the whole browser at the second level.
    let current = if count > 1 && width >= 2*minimum {
        preferred.min(width-minimum)
    } else { width.min(preferred) };
    let earlier = count.saturating_sub(1);
    if earlier == 0 { return (0,current,current); }
    let n = earlier.min(((width-current) / minimum.max(1)) as usize);
    let previous = if n==0 { 0 } else { ((width-current)/n as i32).min(preferred) };
    (earlier-n,previous,current)
}

impl Nav {
    pub(super) fn layout(&self, width: i32) -> (usize,i32,i32) {
        slots(width,self.cols.len(),ui::sc(self.sizing.width),ui::sc(102))
    }

    pub(super) fn rect(&self, r: RECT, c: usize) -> RECT {
        let (first,prev,active) = self.layout(r.right);
        let left = (c-first) as i32 * prev;
        let width = if c+1 == self.cols.len() { active } else { prev };
        RECT { left, right: left+width, ..r }
    }

    pub(super) unsafe fn bounds(&self,w: HWND,c:usize) -> RECT {
        let mut r = RECT::default();
        GetClientRect(w,&mut r);
        self.rect(r,c)
    }

    pub(super) fn column(&self,r:RECT,x:i32) -> usize {
        let (first,prev,_) = self.layout(r.right);
        if prev==0 { return first; }
        (first+(x.max(0)/prev) as usize).min(self.cols.len()-1)
    }

    pub(super) fn page(&self,r:RECT) -> usize { (r.bottom/self.pitch-1).max(1) as usize }

    pub(super) fn hit(&self,r:RECT,x:i32,y:i32) -> Option<(usize,usize)> {
        if x<0 || y<0 || x>=r.right || y>=r.bottom { return None; }
        let c=self.column(r,x);
        if x>=self.rect(r,c).right { return None; }
        if y<self.pitch { return Some((c,0)); }
        if x>=self.row_edge(r,c) { return None; }
        let row=self.cols[c].top+(y/self.pitch) as usize;
        (row<=self.cols[c].count()).then_some((c,row))
    }

    pub(super) unsafe fn paint(&self,w:HWND,r:RECT) {
        let mut ps=std::mem::zeroed();
        let front=BeginPaint(w,&mut ps);
        let dc=CreateCompatibleDC(front);
        let bmp=CreateCompatibleBitmap(front,r.right,r.bottom);
        let old=SelectObject(dc,bmp);
        let p=ui::pal();
        ui::fill(dc,r,p.bg,0);
        SetBkMode(dc,TRANSPARENT as i32);
        let font=ui::font(12,400,ui::ui_face());
        let icons=ui::font(13,400,"Segoe MDL2 Assets");
        let saved=SelectObject(dc,font as _);
        let width=ui::sc(24);
        let flags=DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX;
        let first=self.layout(r.right).0;
        let small = ui::small_icons();
        for (c,col) in self.cols.iter().enumerate().skip(first) {
            let pane=self.rect(r,c);
            if pane.right<=ps.rcPaint.left || pane.left>=ps.rcPaint.right { continue; }
            let head=RECT { bottom:self.pitch, ..pane };
            ui::fill(dc,head,p.hover,0);
            ui::fill(dc,RECT { right:pane.left+1, ..pane },p.line,0);
            ui::fill(dc,RECT { top:self.pitch-1,..head },p.line,0);
            let title=col.path.file_name().unwrap_or(col.path.as_os_str()).to_string_lossy();
            ui::text(dc,if c==first && first>0 { "«" } else { "‹" },RECT {right:head.left+width,..head},p.accent,flags|DT_CENTER);
            ui::text(dc,&title,RECT{left:head.left+width,right:head.right-ui::sc(5),..head},p.accent,flags);
            let right=self.row_edge(r,c);
            let area=RECT{left:pane.left+ui::sc(7),top:self.pitch,right:right-ui::sc(5),bottom:2*self.pitch};
            let note=match &col.body {
                Body::Waiting=>Some("..."),
                Body::Actions(rows,_) if rows.is_empty()=>Some("..."),
                Body::Notice(e)=>Some(e.as_str()),
                Body::Folder(rows) if rows.is_empty()=>Some(t!("Пусто", "Empty folder", tw: "空白資料夾")),
                _=>None
            };
            if let Some(message)=note { ui::text(dc,message,area,p.dim,flags); }
            for n in col.top..col.count().min(col.top+self.page(r)+1) {
                let top=self.pitch*(n-col.top+1) as i32;
                if top>=r.bottom { break; }
                let cell=RECT{left:pane.left+1,top,right,bottom:top+self.pitch};
                let selected=col.selected==Some(n);
                if selected || self.hot==Some((c,n+1)) {
                    ui::fill(dc,cell,if selected { p.active } else { p.hover },0);
                }
                if selected { ui::fill(dc,RECT{right:cell.left+ui::sc(2),..cell},p.accent,0); }
                let (label,mark,arrow,run,sep)=match &col.body {
                    Body::Folder(rows)=>{
                        let e=&rows[n];
                        (e.name.to_string_lossy(),"",e.folder,!e.folder && play::runnable(&e.name),false)
                    }
                    Body::Actions(rows,_)=>{
                        let cmd=&rows[n];
                        (std::borrow::Cow::Borrowed(cmd.label.as_str()),cmd.glyph,actions::branch(cmd.id),false,cmd.divider)
                    }
                    _=>continue,
                };
                if sep { ui::fill(dc,RECT{left:cell.left+5,right:cell.right-5,bottom:top+1,..cell},p.line,0); }
                if let Body::Folder(rows) = &col.body {
                    let side = ui::sc(16).min(self.pitch);
                    let x = cell.left+(width-side)/2;
                    let y = top+(self.pitch-side)/2;
                    if rows[n].folder || jobs::is_archive(Path::new(&rows[n].name)) {
                        ui::draw_folder_glyph(dc,x,y,side,side);
                    } else {
                        let index = self.files.index(w,&col.path,&rows[n],&label);
                        ui::draw_file_icon(small,index,dc,x,y,side,side);
                    }
                } else {
                    SelectObject(dc,icons as _);
                    ui::text(dc,mark,RECT {right:cell.left+width,..cell},p.dim,flags|DT_CENTER);
                    SelectObject(dc,font as _);
                }
                let action=play::mark(cell);
                let end=if arrow || run {action.left} else {cell.right-ui::sc(5)};
                ui::text(dc,&label,RECT{left:cell.left+width,right:end,..cell},p.text,flags);
                if arrow || run { play::paint(dc,action,arrow); }
            }
            self.paint_scroll(dc,r,c);
            ui::fill(dc,RECT{left:pane.right-1,..pane},p.line,0);
        }
        BitBlt(front,0,0,r.right,r.bottom,dc,0,0,SRCCOPY);
        SelectObject(dc,saved);
        SelectObject(dc,old);
        DeleteObject(font as _);
        DeleteObject(icons as _);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(w,&ps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_keeps_each_branch_and_uses_the_active_width() {
        assert_eq!(slots(660,3,200,90),(0,200,200));
        assert_eq!(slots(500,3,200,90),(0,150,200));
        assert_eq!(slots(400,5,200,90),(2,100,200));
        assert_eq!(slots(140,4,200,90),(3,0,140));
        assert_eq!(slots(250,2,320,90),(0,90,160));
    }
}
