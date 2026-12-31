use super::*;
use batch::{Change, Mode, Record, save};
use catalog::Entry;
use std::{fs, io};
pub fn allowed(e: &Entry, refs: usize, scope: &Scope, roots: &Roots) -> bool {
    matches!(e.agent, 0..=6 | catalog::SHARED)
        && history::writable(roots, &e.path)
        && (refs == 1 || e.linked)
        && e.matches(scope)
        && !matches!(scope,Scope::Agent(i) if e.agent!=*i)
        && e.path
            .parent()
            .is_some_and(|p| p.canonicalize().is_ok_and(|d| d == p))
}
pub fn inspect(e: &Entry) -> io::Result<Change> {
    let entry = e.path.clone();
    let folder = entry
        .parent()
        .ok_or(io::Error::other("无效入口"))?
        .to_owned();
    let link = fs::read_link(&entry).ok();
    if e.linked != link.is_some() || folder.canonicalize()? != folder {
        return Err(io::Error::other("共享父目录或入口改变，无法独立撤下"));
    }
    let src = match entry.canonicalize() {
        Ok(p) => p,
        Err(e) if link.is_some() && e.kind() == io::ErrorKind::NotFound => PathBuf::new(),
        Err(e) => return Err(e),
    };
    let (version, mode, info) = if link.is_some() {
        (String::new(), Mode::Unlink, "仅解除该链接，不改动原件。")
    } else {
        (
            package::revision(&entry)?,
            Mode::Remove,
            "保存恢复副本后撤下整个技能包。此位置的所有读取者都将受到影响。",
        )
    };
    Ok(Change {
        src,
        dst: entry.clone(),
        origin: moving::Origin { entry, link },
        base: folder.clone(),
        folder,
        mode,
        version,
        info: info.into(),
        ready: true,
        alias: String::new(),
        after: String::new(),
        previous: String::new(),
    })
}
pub fn remove(log: &Path, r: &Record) -> io::Result<()> {
    let c = &r.item;
    if c.dst.parent() != Some(c.folder.canonicalize()?.as_path()) || !moving::matches(c, &c.dst) {
        return Err(io::Error::other("入口已经改变"));
    }
    if c.mode == Mode::Remove {
        moving::backup(log, r)?;
    }
    save(log, r)?;
    if c.mode == Mode::Unlink {
        let tmp = batch::stage(c, &r.id);
        batch::claim(&c.dst, &tmp)?;
        if !moving::matches(c, &tmp) {
            batch::claim(&tmp, &c.dst)?;
            return Err(io::Error::other("目标已更改"));
        }
        fs::remove_file(&tmp).inspect_err(|_| {
            let _ = batch::claim(&tmp, &c.dst);
        })
    } else {
        moving::detach(r)
    }
}
pub fn restore(log: &Path, r: &mut Record, roots: &Roots) -> io::Result<()> {
    let c = &r.item;
    if c.mode == Mode::Unlink {
        let path = c
            .origin
            .link
            .as_ref()
            .ok_or(io::Error::other("缺少原链接目标"))?;
        links::create(path, &c.dst)?;
    } else {
        moving::restore(log, r, roots)?
    }
    r.state = "已撤销".into();
    save(log, r)
}
impl Client {
    pub fn request_removal(&mut self, ui: &mut Ui, e: Entry) {
        self.batch.generation += 1;
        let id = self.batch.generation;
        self.removal = None;
        self.task(ui)
            .spawn(move || Update::Removal(id, inspect(&e).map_err(|e| e.to_string())));
        ui.open_dialog("remove")
    }
    pub fn remove_ui(&mut self, ui: &mut Ui) {
        ui.dialog("remove")
            .title("确认撤下技能入口")
            .w(530)
            .children(|ui| {
                let c = match &self.removal {
                    Some(Ok(c)) => c,
                    Some(Err(e)) => {
                        ui.text(e).w_fill();
                        return;
                    }
                    None => {
                        ui.text("正在检查…");
                        return;
                    }
                };
                ui.text(&c.info).w_fill();
                ui.text(brief(&c.dst)).selectable().w_fill();
                if let Some(link) = &c.origin.link {
                    ui.text(format!("链接目标 · {}", brief(link)))
                        .w_fill()
                        .muted();
                }
                ui.text("操作记录保留 30 天，可从历史恢复。")
                    .w_fill()
                    .muted();
                let mut run = false;
                ui.row().justify_end().w_fill().gap(7).children(|ui| {
                    if ui.button("取消").ghost().clicked() {
                        ui.close_dialog("remove")
                    }
                    run = ui
                        .button(format!("确认{}", c.mode.title()))
                        .primary()
                        .disabled(self.copying || self.scanning || self.discovery.incomplete)
                        .clicked();
                });
                if run {
                    let mut items = vec![c.clone()];
                    let prior = self.catalog.clone();
                    let roots = self.roots.clone();
                    self.copying = true;
                    self.plan = None;
                    self.task(ui).spawn(move || {
                        moving::recheck(&mut items, roots, &prior);
                        Update::Finished(batch::execute(
                            &batch::journal(),
                            items,
                            &AtomicBool::default(),
                        ))
                    });
                    ui.close_dialog("remove")
                }
            });
    }
}
