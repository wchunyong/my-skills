use super::*;
use batch::{Record, claim, journal, resolve, save, stage};
use package::revision;
use std::{fs, io};
pub const TTL: u64 = 30 * 86400;
#[derive(Default)]
pub struct History {
    pub rows: Vec<Record>,
    pub query: String,
    pub pending: Vec<Record>,
    pub message: String,
    pub purge: Option<Record>,
}
pub fn unresolved(r: &Record) -> bool {
    matches!(r.state.as_str(), "执行中" | "撤销中" | "待恢复")
}
fn purge(log: &Path, r: &Record) -> io::Result<()> {
    if unresolved(r) {
        return Err(io::Error::other("未完成操作不能清理"));
    }
    let path = log.join(&r.id);
    if path.is_dir() {
        fs::remove_dir_all(path)?
    }
    fs::remove_file(log.join(format!("{}.json", r.id)))
}
pub fn read(log: &Path) -> Vec<Record> {
    let mut records = vec![];
    if let Ok(files) = fs::read_dir(log) {
        for f in files.flatten() {
            let p = f.path();
            if p.extension().is_none_or(|x| x != "json")
                || !f.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            if let Ok(bytes) = fs::read(&p)
                && let Ok(r) = serde_json::from_slice::<Record>(&bytes)
                && !r.id.is_empty()
                && r.id.bytes().all(|n| n.is_ascii_digit() || n == b'-')
                && p.file_stem().unwrap() == r.id.as_str()
            {
                if refresh::now().saturating_sub(r.time) > TTL && !unresolved(&r) {
                    let _ = purge(log, &r);
                    continue;
                }
                records.push(r)
            }
        }
    }
    records.sort_by(|a, b| b.id.cmp(&a.id));
    records
}
pub fn writable(r: &Roots, p: &Path) -> bool {
    !r.blocks(p)
        && !sources::managed(p)
        && (r
            .projects
            .iter()
            .chain(&r.known)
            .any(|a| p.starts_with(a) && r.permits(a))
            || catalog::AGENTS[..7]
                .iter()
                .chain([&catalog::AGENTS[catalog::SHARED]])
                .any(|a| p.starts_with(home().join(a.global)))
            || r.sources
                .iter()
                .any(|s| s.writable && p.starts_with(&s.path)))
}
pub fn check_undo(r: &Record, roots: &Roots, data: &Catalog) -> io::Result<()> {
    let c = &r.item;
    if (!unresolved(r) && (r.state != "成功" || refresh::now().saturating_sub(r.time) > TTL))
        || roots.intersects(&c.dst)
        || !writable(roots, &c.dst)
        || !writable(roots, &c.folder)
    {
        return Err(io::Error::other("不可撤销、已过期或授权已撤回"));
    }
    if Some(resolve(&c.base, &c.folder)?.as_path()) != c.dst.parent() {
        return Err(io::Error::other("目标父路径已改变"));
    }
    if data
        .skills
        .iter()
        .any(|s| s.path == c.dst && s.entries.iter().any(|e| e.path.is_symlink()))
    {
        return Err(io::Error::other("已有其他独立链接，保留原件"));
    }
    Ok(())
}
pub fn undo(log: &Path, r: &mut Record, roots: &Roots, data: &Catalog) -> io::Result<()> {
    check_undo(r, roots, data)?;
    if unresolved(r) && recovery::interrupted(log, r, roots)? {
        return Ok(());
    }
    let c = &r.item;
    if matches!(c.mode, batch::Mode::Remove | batch::Mode::Unlink) {
        return removal::restore(log, r, roots);
    }
    if c.mode == batch::Mode::Link {
        return links::undo_link(log, r);
    }
    if c.mode == batch::Mode::Convert
        && (!c.src.join("SKILL.md").is_file()
            || c.src.canonicalize()? != c.src
            || roots.blocks(&c.src)
            || !data.skills.iter().any(|s| s.path == c.src))
    {
        return Err(io::Error::other("原件不再可用或未获授权，保留独立副本"));
    }
    let hold = stage(c, &r.id);
    let path = if c.dst.symlink_metadata().is_ok() {
        &c.dst
    } else if unresolved(r) && hold.is_dir() {
        &hold
    } else {
        return Err(io::Error::other("原目标不存在，请人工核对"));
    };
    let after = if c.after.is_empty() {
        &c.version
    } else {
        &c.after
    };
    if path == &c.dst && (r.identity.is_empty() || r.identity != recovery::identity(path)?) {
        return Err(io::Error::other("无法确认目录为本次创建，保留原状"));
    }
    if &revision(path)? != after {
        return Err(io::Error::other("副本已修改，保留用户内容"));
    }
    if c.mode == batch::Mode::Move {
        if r.state == "成功" && c.origin.entry.symlink_metadata().is_ok() {
            return Err(io::Error::other("原位置已被占用"));
        }
        if !writable(roots, &c.origin.entry) {
            return Err(io::Error::other("需要原位置授权"));
        }
    }
    r.state = "撤销中".into();
    save(log, r)?;
    if c.mode == batch::Mode::Move {
        moving::restore(log, r, roots)?;
    }
    if path != &hold {
        claim(path, &hold)?;
    }
    if &revision(&hold)? != after {
        let _ = claim(&hold, &c.dst);
        return Err(io::Error::other("检测到并发编辑，撤销已暂停"));
    }
    if c.mode == batch::Mode::Convert
        && let Err(e) = links::create(&c.src, &c.dst)
    {
        let _ = claim(&hold, &c.dst);
        return Err(e);
    }
    if c.mode == batch::Mode::Replace
        && let Err(e) = conflict::restore(log, r, roots)
    {
        let _ = claim(&hold, &c.dst);
        return Err(e);
    }
    fs::remove_dir_all(&hold)?;
    r.state = "已撤销".into();
    save(log, r)
}
pub fn undo_many(log: &Path, mut rows: Vec<Record>, roots: Roots, data: Catalog) -> String {
    let data = if cfg!(test) {
        data
    } else {
        moving::fresh(roots.clone(), &data)
    };
    let mut success = 0;
    let mut errors = vec![];
    for r in &mut rows {
        match undo(log, r, &roots, &data) {
            Ok(()) => success += 1,
            Err(e) => errors.push(format!("{} · {e}", brief(&r.item.dst))),
        }
    }
    format!("已撤销 {success} 项  {}", errors.join("\n"))
}
fn date(ts: u64) -> String {
    let t = ts as libc::time_t;
    unsafe {
        let mut local: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut local).is_null() {
            return ts.to_string();
        }
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            local.tm_year + 1900,
            local.tm_mon + 1,
            local.tm_mday,
            local.tm_hour,
            local.tm_min
        )
    }
}
impl Client {
    pub fn history_load(&mut self, ui: &Ui) {
        if cfg!(test) {
            return;
        }
        self.task(ui).spawn(|| Update::History(read(&journal())))
    }
    pub fn request_undo(&mut self, ui: &mut Ui, records: Vec<Record>) {
        self.history.pending = records;
        ui.open_dialog("undo")
    }
    pub fn history_ui(&mut self, ui: &mut Ui) {
        ui.dialog("history")
            .title("操作记录 · 本机保留 30 天")
            .w(666)
            .children(|ui| {
                ui.text_input(&mut self.history.query)
                    .placeholder("搜索日期、项目或技能路径")
                    .w_fill();
                let mut undo = vec![];
                let mut purge_row = None;
                let mut compare = None;
                let mut restore = None;
                let q = self.history.query.to_lowercase();
                ui.scroll().h(335).w_fill().children(|ui| {
                    ui.column().w_fill().gap(7).children(|ui| {
                        for r in &self.history.rows {
                            let line = format!(
                                "{}  {}   {}  →  {}",
                                r.item.mode.title(),
                                date(r.time),
                                brief(&r.item.src),
                                brief(&r.item.dst)
                            );
                            if !line.to_lowercase().contains(&q) {
                                continue;
                            }
                            ui.text(line).w_fill().selectable();
                            if unresolved(r) {
                                ui.text(format!(
                                    "未完成 · {} · 请核对原件与目标，保留恢复材料 {}",
                                    r.item.info,
                                    brief(&journal().join(&r.id))
                                ))
                                .w_fill()
                                .muted();
                            }
                            ui.row().w_fill().gap(6).children(|ui| {
                                ui.text(format!("{} · 至 {}", r.state, date(r.time + TTL)))
                                    .muted()
                                    .w_fill()
                                    .truncate();
                                if r.state == "成功" || unresolved(r) {
                                    if matches!(
                                        r.item.mode,
                                        batch::Mode::Copy
                                            | batch::Mode::Move
                                            | batch::Mode::Replace
                                    ) && ui.button("比较").small().clicked()
                                    {
                                        compare = Some(r.clone())
                                    }
                                    if matches!(
                                        r.item.mode,
                                        batch::Mode::Move
                                            | batch::Mode::Remove
                                            | batch::Mode::Replace
                                    ) && r.item.origin.link.is_none()
                                        && ui.button("另存备份").small().clicked()
                                    {
                                        restore = Some(r.clone())
                                    }
                                    if ui
                                        .button(if unresolved(r) {
                                            "核对恢复"
                                        } else {
                                            "撤销"
                                        })
                                        .small()
                                        .clicked()
                                    {
                                        undo = vec![r.clone()]
                                    }
                                    if !r.group.is_empty()
                                        && ui.button("撤销同批").small().clicked()
                                    {
                                        undo = self
                                            .history
                                            .rows
                                            .iter()
                                            .filter(|x| x.group == r.group && x.state == "成功")
                                            .cloned()
                                            .collect()
                                    }
                                }
                                if !unresolved(r) && ui.button("清理").small().ghost().clicked() {
                                    purge_row = Some(r.clone())
                                }
                            });
                            ui.separator();
                        }
                    });
                });
                if let Some(r) = compare {
                    ui.close_dialog("history");
                    let roots = self.roots.clone();
                    let data = self.catalog.clone();
                    self.task(ui).spawn(move || {
                        Update::HistoryDiff(
                            recovery::compare(&r, &roots, &data).unwrap_or_else(|e| e.to_string()),
                        )
                    });
                }
                if let Some(r) = restore {
                    self.history.purge = Some(r);
                    ui.close_dialog("history");
                    ui.open_dialog("restore-as")
                }
                if !undo.is_empty() {
                    ui.close_dialog("history");
                    self.request_undo(ui, undo)
                }
                if let Some(r) = purge_row {
                    self.history.purge = Some(r);
                    ui.close_dialog("history");
                    ui.open_dialog("purge")
                }
            });
        ui.dialog("restore-as")
            .title("从恢复副本另存")
            .w(510)
            .children(|ui| {
                if let Some(r) = &self.history.purge {
                    ui.text("选择已授权的项目技能目录或个人技能目录。保留原路径现有内容。")
                        .w_fill();
                    ui.text(brief(&recovery::backup_path(&journal(), r)))
                        .selectable()
                        .w_fill();
                    if ui.button("选择目标目录…").primary().clicked() {
                        ui.show_file_dialog("recover-dir", cpui::FileDialog::open_folder());
                        ui.close_dialog("restore-as")
                    }
                }
            });
        if let Some([dir]) = ui.file_dialog_result("recover-dir")
            && let Some(r) = self.history.purge.take()
        {
            let roots = self.roots.clone();
            let dir = dir.clone();
            self.task(ui).spawn(move || {
                Update::HistoryDiff(
                    recovery::export(&journal(), &r, &roots, &dir)
                        .unwrap_or_else(|e| e.to_string()),
                )
            });
        }
        ui.dialog("purge")
            .title("永久清理本次记录和恢复副本")
            .w(490)
            .children(|ui| {
                if let Some(r) = &self.history.purge {
                    ui.text(format!(
                        "清理后将无法恢复 {} 的本次修改。",
                        brief(&r.item.dst)
                    ))
                    .w_fill();
                    if ui.button("确认清理").outline().clicked() {
                        self.status = purge(&journal(), r)
                            .map(|_| "已清理".to_owned())
                            .unwrap_or_else(|e| e.to_string());
                        self.history_load(ui);
                        ui.close_dialog("purge")
                    }
                }
            });
        ui.dialog("undo").title("确认撤销").w(580).children(|ui| {
            ui.text("只回退列出的操作。已修改、被新链接引用或已撤权的内容将保留。")
                .w_fill();
            ui.scroll().h(180).w_fill().children(|ui| {
                ui.column().w_fill().children(|ui| {
                    for r in &self.history.pending {
                        ui.text(brief(&r.item.dst)).w_fill().selectable();
                    }
                });
            });
            ui.row().gap(8).w_fill().justify_end().children(|ui| {
                if ui.button("取消").ghost().clicked() {
                    ui.close_dialog("undo")
                }
                if ui
                    .button("检查并撤销")
                    .disabled(self.copying || self.scanning || self.discovery.incomplete)
                    .primary()
                    .clicked()
                {
                    let rows = std::mem::take(&mut self.history.pending);
                    let roots = self.roots.clone();
                    let data = self.catalog.clone();
                    self.copying = true;
                    self.task(ui)
                        .spawn(move || Update::Undone(undo_many(&journal(), rows, roots, data)));
                    ui.close_dialog("undo")
                }
            });
        });
        ui.dialog("undo-result")
            .title("恢复结果")
            .w(550)
            .children(|ui| {
                ui.text_input(&mut self.history.message)
                    .multiline(8)
                    .w_fill()
                    .read_only();
                if ui.button("完成").primary().clicked() {
                    ui.close_dialog("undo-result")
                }
            });
    }
}
