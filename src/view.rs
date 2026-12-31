use super::*;
use catalog::{AGENTS, SHARED};
use cpui::{FileDialog, IconName as I, Shortcut};
use std::process::Command;
const SIDE: Color = Color::hex(0x17191e);
const LIST: Color = Color::hex(0x191b20);
const ACTIVE: Color = Color::hex(0x283c58);
const HOVER: Color = Color::hex(0x262b34);
const GOLD: Color = Color::hex(0xebbd82);
const GREEN: Color = Color::hex(0x75c9b0);
fn action(ui: &mut Ui, icon: I, label: &str) -> bool {
    let r = ui
        .button(label)
        .icon(icon)
        .icon_only()
        .small()
        .ghost()
        .response();
    ui.tooltip(&r, label);
    r.clicked()
}
fn label(ui: &mut Ui, text: &str) {
    ui.text(text).text_size(12).font_semibold().muted();
}
pub(crate) fn locate(p: &Path) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer")
        .arg(format!("/select,{}", p.display()))
        .spawn();
    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open")
        .arg(p.parent().unwrap_or(p))
        .spawn();
}
fn agent_icon(i: usize) -> (I, Color) {
    let (icon, c) = match i {
        0 => (I::Terminal, 0x92baff),
        1 => (I::Sparkle, 0xef9972),
        2 => (I::Code, 0xc7cdd9),
        3 => (I::Cpu, 0xd8adf5),
        4 => (I::Sparkle, 0x83c3f9),
        5 => (I::Braces, 0x72cec4),
        6 => (I::Cpu, 0x84a9ff),
        7 => (I::Package, 0xfdad77),
        8 => (I::Zap, 0xf3867b),
        SHARED => (I::Layers, 0x78cbb7),
        _ => (I::Terminal, 0xb7c5da),
    };
    (icon, Color::hex(c))
}
impl Client {
    pub(super) fn draw(&mut self, ui: &mut Ui) {
        if let Some([p]) = ui.file_dialog_result("project") {
            self.projects(ui, p.clone(), false)
        }
        if ui.shortcut_pressed(Shortcut::command('r')) {
            if let Scope::Project(p) = &self.scope {
                self.quick(ui, Some(p.clone()))
            } else {
                self.rescan(ui)
            }
        }
        self.batch.hint.clear();
        let (mut l, mut m) = (self.left, self.middle);
        ui.resizable(&mut l)
            .min(174)
            .max(350)
            .min_rest(650)
            .first(|ui| self.sidebar(ui))
            .second(|ui| {
                ui.resizable(&mut m)
                    .min(240)
                    .max(540)
                    .min_rest(370)
                    .first(|ui| self.list(ui))
                    .second(|ui| self.detail(ui));
            });
        self.left = l;
        self.middle = m;
        ui.row()
            .h(29)
            .w_fill()
            .bg(SIDE)
            .gap(9)
            .px(13)
            .children(|ui| {
                let t = ui.theme();
                ui.icon(if self.scanning { I::Refresh } else { I::Layers })
                    .size(13)
                    .text_color(if self.scanning { GOLD } else { GREEN });
                ui.text(format!(
                    "{} 个技能   /   {} 个项目",
                    self.catalog.skills.len(),
                    self.catalog.projects.len()
                ))
                .muted()
                .text_size(12);
                if self.scanning {
                    let paused = self.discovery.paused.load(Ordering::Relaxed);
                    if ui
                        .button(if paused { "继续" } else { "暂停" })
                        .small()
                        .ghost()
                        .clicked()
                    {
                        self.discovery.paused.store(!paused, Ordering::Relaxed)
                    }
                    if ui.button("停止").small().ghost().clicked() {
                        self.stop.store(true, Ordering::Relaxed)
                    }
                } else if self.copying {
                    ui.text("正在执行…");
                    if ui.button("取消剩余").small().clicked() {
                        self.batch.cancel.store(true, Ordering::Relaxed)
                    }
                }
                let note = if self.scanning {
                    self.discovery.progress.clone()
                } else if !self.status.is_empty() {
                    self.status.clone()
                } else {
                    brief(&self.file)
                };
                let r = ui
                    .text(&note)
                    .w_fill()
                    .truncate_middle()
                    .text_size(12)
                    .text_color(t.muted_foreground)
                    .response();
                ui.tooltip(&r, &note);
                if !self.status.is_empty() && action(ui, I::Close, "关闭提示") {
                    self.status.clear()
                }
                if let Some(d) = &self.doc {
                    ui.text(if d.size < 1024 {
                        format!("{} B", d.size)
                    } else {
                        format!("{:.1} KB", d.size as f32 / 1024.)
                    })
                    .text_size(12)
                    .muted();
                }
            });
        if let Some(s) = ui.drag_payload::<Vec<PathBuf>>() {
            let text = format!(
                "{} {} 项  {}",
                self.batch.next.unwrap_or_default().title(),
                s.len(),
                self.batch.hint
            );
            ui.drag_preview(|ui| {
                ui.row().p(8).gap(6).bg(ACTIVE).rounded(6).children(|ui| {
                    ui.icon(I::Package);
                    ui.text(text);
                });
            });
        }
        self.history_ui(ui);
        self.conflict_ui(ui);
        self.remove_ui(ui);
        self.placement_ui(ui);
        self.distribute(ui);
        self.compare_ui(ui);
        self.filters(ui);
        self.project_ui(ui);
        self.discovery_ui(ui);
        self.sources_ui(ui);
        self.dialogs(ui)
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.column().fill().bg(SIDE).children(|ui| {
            ui.row().w_fill().h(54).px(16).gap(10).children(|ui| {
                let t = ui.theme();
                ui.icon(I::Layers).size(23).text_color(t.accent);
                ui.text("My Skills").font_bold().text_size(17);
                ui.spacer();
                if action(ui, I::Refresh, "重新发现全部已授权范围 · ⌘R 可刷新当前项目")
                {
                    self.rescan(ui)
                }
            });
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().px(9).gap(2).children(|ui| {
                    self.nav(ui, Scope::All);
                    self.nav(ui, Scope::Global);
                    self.nav(ui, Scope::Links);
                    if !self.catalog.issues.is_empty() {
                        self.nav(ui, Scope::Issues)
                    }
                    ui.row()
                        .px(10)
                        .h(40)
                        .pt(9)
                        .children(|ui| label(ui, "全局 Agent"));
                    for &i in &self.catalog.agents.clone() {
                        self.nav(ui, Scope::Agent(i))
                    }
                    ui.row().w_fill().h(42).pl(10).pr(5).pt(8).children(|ui| {
                        label(ui, "项目");
                        ui.spacer();
                        if action(ui, I::Plus, "添加单个项目") {
                            ui.show_file_dialog(
                                "project",
                                FileDialog::open_folder().title("添加项目"),
                            )
                        }
                    });
                    if (!self.catalog.candidates.is_empty()
                        || !self.roots.ignored.is_empty()
                        || !self.roots.associated.is_empty())
                        && ui
                            .button(format!(
                                "待确认 {} · 忽略与关联",
                                self.catalog.candidates.len()
                            ))
                            .ghost()
                            .small()
                            .w_fill()
                            .clicked()
                    {
                        ui.open_dialog("candidates")
                    }
                    if self.catalog.projects.is_empty() {
                        ui.column().w_fill().px(10).py(4).children(|ui| {
                            ui.text("选择项目，或扫描包含多个项目的文件夹。")
                                .w_fill()
                                .muted()
                                .line_height(19)
                                .text_size(12);
                        });
                    }
                    for p in self.catalog.projects.clone() {
                        self.nav(ui, Scope::Project(p.clone()));
                        if self.batch.expanded.as_ref() == Some(&p)
                            && !self.catalog.offline.contains(&p)
                        {
                            ui.column().w_fill().pl(16).gap(2).children(|ui| {
                                for dir in self.catalog.locations(&p) {
                                    let title = if dir == p {
                                        "项目根目录".into()
                                    } else {
                                        dir.strip_prefix(&p).unwrap_or(&dir).display().to_string()
                                    };
                                    self.drop_point(ui, &dir, SHARED, title);
                                    ui.flow().w_fill().gap(2).children(|ui| {
                                        for a in [0, 1, 2, 3, 4, 5, 6] {
                                            self.drop_point(ui, &dir, a, AGENTS[a].name.into());
                                        }
                                    });
                                }
                            });
                        }
                    }
                });
            });
            ui.column().w_fill().p(12).gap(8).children(|ui| {
                if ui
                    .button("扫描项目目录")
                    .icon(I::FolderPlus)
                    .w_fill()
                    .outline()
                    .clicked()
                {
                    self.discovery.volumes.clear();
                    ui.open_dialog("discover")
                }
                if ui
                    .button("操作记录与撤销")
                    .ghost()
                    .small()
                    .w_fill()
                    .disabled(self.copying)
                    .clicked()
                {
                    ui.open_dialog("history")
                }
                if ui
                    .button("管理扫描范围")
                    .disabled(self.copying)
                    .ghost()
                    .small()
                    .w_fill()
                    .clicked()
                {
                    ui.open_dialog("roots")
                }
            });
        });
    }
    fn nav(&mut self, ui: &mut Ui, s: Scope) {
        let t = ui.theme();
        let selected = s == self.scope;
        let (icon, tint) = match &s {
            Scope::All => (I::Layers, t.foreground),
            Scope::Global => (I::Globe, t.foreground),
            Scope::Links => (I::Link, t.foreground),
            Scope::Issues => (I::Alert, GOLD),
            Scope::Agent(i) => agent_icon(*i),
            Scope::Project(_) => (I::Folder, GOLD),
        };
        let count = self.counts.get(&s).copied().unwrap_or(0);
        ui.key(&s, |ui| {
            let (_, r) = ui
                .row()
                .w_fill()
                .h(33)
                .px(10)
                .gap(10)
                .rounded(6)
                .bg(if selected { ACTIVE } else { SIDE })
                .hover(|v| v.bg(if selected { ACTIVE } else { HOVER }))
                .children_with_response(|ui| {
                    if let Scope::Project(p) = &s {
                        let open = self.batch.expanded.as_ref() == Some(p);
                        if action(
                            ui,
                            if open {
                                I::ChevronDown
                            } else {
                                I::ChevronRight
                            },
                            "展开投放目标",
                        ) {
                            self.batch.expanded = (!open).then(|| p.clone());
                        }
                    }
                    ui.icon(icon)
                        .size(16)
                        .text_color(if selected { t.accent } else { tint });
                    let mut caption = s.label();
                    if let Scope::Project(p) = &s {
                        if self
                            .catalog
                            .projects
                            .iter()
                            .any(|q| p != q && q.file_name() == p.file_name())
                        {
                            caption = brief(p)
                        }
                        if self.catalog.offline.contains(p) {
                            caption = format!("离线 · {caption}")
                        }
                    }
                    ui.text(caption)
                        .w_fill()
                        .truncate()
                        .text_color(if selected { t.accent } else { t.foreground });
                    ui.text(count).text_size(12).muted().tabular_nums(true);
                });
            if r.clicked() {
                self.switch(ui, s.clone())
            }
            if let Scope::Project(p) = &s {
                ui.tooltip(&r, brief(p));
            } else if let Scope::Agent(i) = &s {
                let info = match *i {
                    catalog::MANAGED => "只读 · 系统或插件来源".into(),
                    catalog::CUSTOM => "用户添加的来源".into(),
                    SHARED => "多个客户端可能读取 ~/.agents/skills".into(),
                    _ => format!(
                        "~/{} · {} · 含兼容来源",
                        AGENTS[*i].global,
                        if self.catalog.detected.contains(i) {
                            "找到客户端命令"
                        } else {
                            "仅检测到目录"
                        }
                    ),
                };
                ui.tooltip(&r, info);
            }
            if !self.copying {
                let mut drop = ui.drop_target::<Vec<PathBuf>>(&r);
                if drop.hovered() {
                    if !matches!(&s,Scope::Project(p) if self.catalog.offline.contains(p))
                        && matches!(
                            s,
                            Scope::Global
                                | Scope::Project(_)
                                | Scope::Agent(0..=6)
                                | Scope::Agent(SHARED)
                        )
                    {
                        let agent = if let Scope::Agent(i) = s { i } else { SHARED };
                        let project = if let Scope::Project(ref p) = s {
                            Some(p.as_path())
                        } else {
                            None
                        };
                        let target = batch::Target::new(project, agent);
                        self.batch.hint = brief(&target.folder);
                        if let Some(src) = drop.drop() {
                            self.begin(ui, src, Some(target))
                        }
                    } else {
                        self.batch.hint = "无法写入此位置".into()
                    }
                }
            }
        });
    }
    fn list(&mut self, ui: &mut Ui) {
        let t = ui.theme();
        ui.column().fill().bg(LIST).children(|ui| {
            ui.row().w_fill().px(16).gap(9).h(54).children(|ui| {
                let total = self
                    .rows
                    .iter()
                    .filter(|r| matches!(r, Row::Skill(_)))
                    .count();
                let caption = if self.filters.effective {
                    format!(
                        "{} · 此处可用",
                        AGENTS[self.filters.agent.unwrap_or(0)].name
                    )
                } else {
                    self.scope.label()
                };
                ui.text(format!("{caption}  {total}"))
                    .text_size(15)
                    .font_semibold()
                    .truncate()
                    .w_fill();
                if matches!(self.scope, Scope::Project(_))
                    && action(ui, I::Folder, "项目归属与重新关联")
                {
                    ui.open_dialog("project")
                }
                if matches!(self.scope, Scope::Project(_))
                    && action(ui, I::MinusCircle, "从列表移出项目")
                {
                    ui.open_dialog("forget")
                }
                if action(ui, I::Shrink, "折叠文件树") {
                    self.expanded.clear();
                    self.rebuild()
                }
            });
            if self.scope == Scope::Issues {
                ui.scroll().fill().children(|ui| {
                    ui.column().w_fill().px(16).gap(15).children(|ui| {
                        if ui.button("重新检查").outline().clicked() {
                            self.rescan(ui)
                        }
                        if !self.catalog.pending.is_empty() {
                            ui.text("外部链接 · 授权前不会读取包内容。可逐个核对来源。")
                                .w_fill()
                                .muted();
                            for (dir, n) in &self.catalog.pending {
                                ui.text(brief(dir)).w_fill().selectable();
                                if ui
                                    .button(format!("核对来源 · {n} 条链接"))
                                    .outline()
                                    .small()
                                    .clicked()
                                {
                                    self.extra = sources::Source {
                                        label: format!(
                                            "{}/{}",
                                            dir.parent().map(name).unwrap_or_default(),
                                            name(dir)
                                        ),
                                        path: dir.clone(),
                                        ..Default::default()
                                    };
                                    self.sample =
                                        "保存后将读取此目录下所有标准包。默认只读。".into();
                                    ui.open_dialog("extra");
                                }
                            }
                        }
                        for e in self.catalog.broken.clone() {
                            ui.text(brief(&e.path)).w_fill().selectable();
                            if removal::allowed(&e, 1, &Scope::All, &self.roots)
                                && ui.button("解除失效链接…").small().clicked()
                            {
                                self.request_removal(ui, e)
                            }
                        }
                        for s in &self.catalog.issues {
                            ui.text(s).w_fill().selectable().line_height(21);
                        }
                    });
                });
                return;
            }
            ui.row().w_fill().px(12).pb(10).children(|ui| {
                let r = ui
                    .text_input(&mut self.query)
                    .icon(I::Search)
                    .w_fill()
                    .placeholder("搜索技能、描述或路径")
                    .response();
                if ui.shortcut_pressed(Shortcut::command('f')) {
                    ui.focus(&r)
                }
                if r.changed() {
                    self.filter(ui)
                }
                if ui
                    .button(if self.filters == Default::default() {
                        "筛选"
                    } else {
                        "已筛选"
                    })
                    .ghost()
                    .small()
                    .clicked()
                {
                    ui.open_dialog("filters")
                }
                if !self.query.is_empty() && action(ui, I::Close, "清空搜索") {
                    self.query.clear();
                    self.filter(ui)
                }
            });
            if self.rows.is_empty() {
                ui.column().fill().px(16).py(18).children(|ui| {
                    ui.text(if self.scanning {
                        "正在读取技能…"
                    } else if !self.query.is_empty() {
                        "没有匹配项，试试其他关键词"
                    } else {
                        if matches!(self.scope, Scope::Project(_)) && !self.filters.effective {
                            "本项目没有自己的技能，打开筛选查看「此处可用」"
                        } else {
                            "此位置暂无技能"
                        }
                    })
                    .muted()
                    .w_fill();
                });
                return;
            }
            let jump = self.shortcuts(ui);
            self.multi_bar(ui);
            let mut chosen = None;
            ui.key((&self.scope, &self.query), |ui| {
                let list = ui
                    .list(self.rows.len())
                    .row_height(33)
                    .fill()
                    .show(|ui, index| {
                        let row = &self.rows[index];
                        let (title, path, depth, icon, color, selected, linked, arrow) = match row {
                            Row::Skill(i) => {
                                let s = &self.catalog.skills[*i];
                                let open = self.expanded.contains(&s.path);
                                (
                                    s.title.clone(),
                                    &s.path,
                                    0,
                                    if open { I::FolderOpen } else { I::Folder },
                                    if open { t.accent } else { GOLD },
                                    self.batch.marked.contains(&s.path)
                                        || (self.batch.marked.is_empty()
                                            && self.selected == Some(*i)),
                                    s.linked(),
                                    true,
                                )
                            }
                            Row::File(f, depth) => {
                                let (ic, c) = if f.dir {
                                    (
                                        if self.expanded.contains(&f.path) {
                                            I::FolderOpen
                                        } else {
                                            I::Folder
                                        },
                                        GOLD,
                                    )
                                } else {
                                    match f.path.extension().and_then(|v| v.to_str()).unwrap_or("")
                                    {
                                        "md" | "markdown" => (I::FileText, t.accent),
                                        "jpg" | "jpeg" | "png" => (I::FileImage, GREEN),
                                        "py" | "js" | "sh" | "ts" | "rs" => (I::FileCode, GREEN),
                                        "yaml" | "json" | "toml" => (I::Braces, GOLD),
                                        _ => (I::File, t.muted_foreground),
                                    }
                                };
                                (
                                    name(&f.path),
                                    &f.path,
                                    *depth,
                                    ic,
                                    c,
                                    self.file == f.path,
                                    f.link,
                                    f.dir,
                                )
                            }
                        };
                        let bg = if selected {
                            if depth == 0 {
                                Color::hex(0x222e3e)
                            } else {
                                ACTIVE
                            }
                        } else {
                            LIST
                        };
                        let (_, r) = ui
                            .row()
                            .fill()
                            .mx(7)
                            .my(1)
                            .pl(8 + depth.min(6) as i32 * 16)
                            .pr(8)
                            .gap(7)
                            .rounded(5)
                            .bg(bg)
                            .hover(|v| v.bg(if selected { bg } else { HOVER }))
                            .children_with_response(|ui| {
                                if arrow {
                                    ui.icon(if self.expanded.contains(path) {
                                        I::ChevronDown
                                    } else {
                                        I::ChevronRight
                                    })
                                    .size(13)
                                    .text_color(t.muted_foreground);
                                } else {
                                    ui.row().w(13).children(|_| {});
                                }
                                ui.icon(icon).size(16).text_color(color);
                                ui.text(&title)
                                    .text_color(if selected {
                                        t.accent
                                    } else if depth > 0 {
                                        Color::hex(0xb6bfcc)
                                    } else {
                                        t.foreground
                                    })
                                    .w_fill()
                                    .truncate();
                                if let Row::Skill(i) = row {
                                    let skill = &self.catalog.skills[*i];
                                    let same = |other: &catalog::Skill| other.title == skill.title;
                                    if self.catalog.skills.get(i + 1).is_some_and(same)
                                        || i.checked_sub(1)
                                            .and_then(|j| self.catalog.skills.get(j))
                                            .is_some_and(same)
                                    {
                                        let first = skill
                                            .entries
                                            .iter()
                                            .find(|e| e.matches(&self.scope))
                                            .unwrap_or(&skill.entries[0]);
                                        let origin = first
                                            .project
                                            .as_deref()
                                            .map(name)
                                            .unwrap_or_else(|| AGENTS[first.agent].name.into());
                                        ui.text(if origin.chars().count() > 13 {
                                            format!(
                                                "{}…",
                                                origin.chars().take(12).collect::<String>()
                                            )
                                        } else {
                                            origin
                                        })
                                        .text_size(11)
                                        .muted();
                                    }
                                }
                                if linked {
                                    ui.icon(I::Link).size(12).text_color(t.muted_foreground);
                                }
                            });
                        ui.tooltip(&r, brief(path));
                        if depth == 0 {
                            ui.drag_source(&r, || self.payload(path));
                        }
                        if r.clicked() {
                            chosen = Some(row.clone())
                        }
                    });
                if let Some(row) = jump {
                    ui.scroll_to_row(&list, row)
                }
            });
            match chosen {
                Some(Row::Skill(i)) => {
                    let mods = ui.input();
                    self.mark(i, mods.command, mods.shift);
                    if !mods.command && !mods.shift {
                        self.select(ui, i, true)
                    }
                }
                Some(Row::File(f, _)) if f.dir => self.expand(ui, f.path),
                Some(Row::File(f, _)) => self.load(ui, f.path),
                _ => (),
            }
        });
    }
    fn detail(&mut self, ui: &mut Ui) {
        let t = ui.theme();
        let Some(i) = self.selected else {
            ui.column().fill().center().gap(12).children(|ui| {
                ui.icon(if self.scope == Scope::Issues {
                    I::Alert
                } else {
                    I::Layers
                })
                .size(32)
                .text_color(t.muted_foreground);
                ui.text(if self.scope == Scope::Issues {
                    "检查入口路径与访问权限"
                } else if self.scanning {
                    "正在读取本地技能…"
                } else {
                    "选择一项技能查看详情"
                })
                .muted();
            });
            return;
        };
        let s = &self.catalog.skills[i];
        let main = self.file == s.path.join("SKILL.md");
        let sub = self.file.strip_prefix(&s.path).unwrap_or(&self.file);
        ui.column().fill().children(|ui| {
            ui.row().w_fill().h(54).gap(9).px(17).children(|ui| {
                ui.icon(I::FileText).size(16).text_color(t.accent);
                let r = ui
                    .text(format!("{}  /  {}", s.title, sub.display()))
                    .w_fill()
                    .truncate_middle()
                    .text_size(13)
                    .response();
                ui.tooltip(&r, self.file.display());
                if self.doc.as_ref().is_some_and(|d| !d.blocks.is_empty()) {
                    ui.segmented(&mut self.raw).small().children(|g| {
                        g.item(false, "阅读");
                        g.item(true, "源码");
                    });
                }
                if ui.button("比较").ghost().small().clicked() {
                    ui.open_dialog("compare")
                }
                if action(ui, I::Copy, "复制文件内容")
                    && let Some(doc) = &self.doc
                {
                    if doc.image.is_none() {
                        ui.copy_text(&doc.text);
                        self.status = "已复制预览文本".into()
                    } else {
                        ui.copy_text(self.file.display());
                        self.status = "已复制图片路径".into()
                    }
                }
                if action(ui, I::FolderOpen, "在文件管理器中显示") {
                    locate(&self.file)
                }
                if action(ui, I::Info, "查看来源与引用") {
                    ui.open_dialog("sources")
                }
            });
            ui.separator();
            if let Some((_, reason)) = self.states.get(&i) {
                ui.text(reason).w_fill().text_color(GOLD).text_size(12);
            }
            if self.loading {
                ui.text("正在读取…").muted();
                return;
            }
            if !self.error.is_empty() {
                ui.column().fill().p(26).children(|ui| {
                    ui.text(&self.error).w_fill().text_color(GOLD);
                });
                return;
            }
            let Some(doc) = &mut self.doc else { return };
            if doc.short {
                ui.text("大文件仅展示前 512 KiB").text_color(GOLD);
            }
            ui.key((&self.file, self.raw), |ui| {
                if let Some(img) = &doc.image {
                    let (w, h) = img.size();
                    let width = (ui.available_width() - 56.).clamp(100., w.max(100) as f32);
                    ui.scroll().fill().p(24).children(|ui| {
                        ui.image(img).size(width, width * h as f32 / w as f32);
                    });
                } else if self.raw || doc.blocks.is_empty() {
                    ui.column().fill().p(12).children(|ui| {
                        ui.text_input(&mut doc.text)
                            .multiline(12)
                            .mono()
                            .read_only()
                            .w_fill()
                            .h_fill();
                    });
                } else {
                    ui.scroll().fill().children(|ui| {
                        ui.column()
                            .w_fill()
                            .px(30)
                            .pt(22)
                            .pb(44)
                            .gap(10)
                            .children(|ui| {
                                if main {
                                    ui.row().w_fill().gap(8).children(|ui| {
                                        ui.icon(I::Package).size(19).text_color(t.accent);
                                        ui.text(&s.title)
                                            .font_semibold()
                                            .text_size(19)
                                            .w_fill()
                                            .truncate();
                                    });
                                    ui.row().w_fill().gap(8).children(|ui| {
                                        let first = s
                                            .entries
                                            .iter()
                                            .find(|e| e.matches(&self.scope))
                                            .unwrap_or(&s.entries[0]);
                                        ui.text(AGENTS[first.agent].name)
                                            .text_size(12)
                                            .text_color(GREEN);
                                        ui.text("·").muted();
                                        ui.text(if first.project.is_some() {
                                            "项目"
                                        } else {
                                            "全局"
                                        })
                                        .text_size(12)
                                        .muted();
                                        if s.linked() {
                                            ui.icon(I::Link)
                                                .size(12)
                                                .text_color(t.muted_foreground);
                                            ui.text("软链接").text_size(12).muted();
                                        }
                                        if s.entries.len() > 1 {
                                            ui.text(format!("{} 个入口", s.entries.len()))
                                                .muted()
                                                .text_size(12);
                                        }
                                    });
                                    if !s.description.is_empty() {
                                        ui.text(&s.description)
                                            .text_size(13)
                                            .line_height(21)
                                            .line_clamp(4)
                                            .muted()
                                            .w_fill()
                                            .selectable();
                                    }
                                    ui.row().w_fill().h(1).my(6).bg(t.border).children(|_| {});
                                }
                                reader::render(ui, &doc.blocks);
                            });
                    });
                }
            });
        });
    }
    fn dialogs(&mut self, ui: &mut Ui) {
        let mut remove = None;
        ui.dialog("sources")
            .title("技能来源与引用")
            .w(510)
            .children(|ui| {
                if let Some(i) = self.selected {
                    let s = &self.catalog.skills[i];
                    ui.text(format!(
                        "调用名 /{} · {} 个入口 · {} 秒前检查",
                        s.title,
                        s.entries.len(),
                        refresh::now().saturating_sub(self.watch.checked)
                    ))
                    .w_fill();
                    label(ui, "真实目录");
                    ui.text(brief(&s.path)).w_fill().selectable();
                    ui.scroll().w_fill().h(230).children(|ui| {
                        ui.column().w_fill().gap(5).children(|ui| {
                            for entry in &s.entries {
                                ui.separator();
                                ui.text(format!(
                                    "{}  ·  {}",
                                    AGENTS[entry.agent].name,
                                    if entry.linked {
                                        "链接"
                                    } else {
                                        "本地目录"
                                    }
                                ))
                                .font_semibold();
                                ui.text(brief(&entry.path)).w_fill().muted().selectable();
                                if removal::allowed(
                                    entry,
                                    s.entries.len(),
                                    &self.scope,
                                    &self.roots,
                                ) {
                                    if ui
                                        .button(if entry.linked {
                                            "解除此链接…"
                                        } else {
                                            "移除实际内容…"
                                        })
                                        .outline()
                                        .small()
                                        .clicked()
                                    {
                                        remove = Some(entry.clone());
                                        ui.close_dialog("sources")
                                    }
                                } else {
                                    ui.text("继承、共享、托管或非当前范围入口，不能单独移除")
                                        .muted()
                                        .w_fill();
                                }
                                let readers = AGENTS[..SHARED]
                                    .iter()
                                    .enumerate()
                                    .filter(|(i, _)| availability::accepts(*i, entry.agent))
                                    .map(|(_, a)| a.name)
                                    .collect::<Vec<_>>();
                                if !readers.is_empty() {
                                    ui.text(format!("可能读取 · {}", readers.join("、")))
                                        .muted()
                                        .w_fill();
                                }
                                if entry.agent == catalog::CUSTOM {
                                    for source in &self.roots.sources {
                                        if entry.path.starts_with(&source.path) {
                                            ui.text(&source.label).w_fill();
                                        }
                                    }
                                }
                            }
                        });
                    });
                    if ui.button("复制真实路径").outline().clicked() {
                        ui.copy_text(s.path.display());
                        ui.close_dialog("sources")
                    }
                }
            });
        if let Some(entry) = remove {
            self.request_removal(ui, entry)
        }
        ui.dialog("roots")
            .title("管理扫描范围")
            .w(520)
            .children(|ui| {
                ui.scroll().w_fill().h(335).children(|ui| {
                    ui.column().gap(8).w_fill().children(|ui| {
                        self.exclusions_ui(ui);
                        self.manage_sources(ui);
                        ui.text("移出授权后，重叠范围与明确添加的项目仍可访问。历史和恢复副本保留 30 天，可在操作记录清理。")
                            .w_fill()
                            .muted();
                        for p in self.roots.parents.clone() {
                            let overlap=self.roots.projects.iter().chain(&self.roots.parents).filter(|q|*q!=&p&&(q.starts_with(&p)||p.starts_with(q))).map(|q|brief(q)).collect::<Vec<_>>();
                            if !overlap.is_empty(){ui.text(format!("重叠授权 · {}",overlap.join("、"))).muted().w_fill();}
                            ui.row().w_fill().gap(8).children(|ui| {
                                ui.text(brief(&p)).w_fill().truncate_middle();
                                if ui.button("复扫").small().clicked() {
                                    self.quick(ui, Some(p.clone()));
                                    ui.close_dialog("roots")
                                }
                                if ui.button("移出").outline().small().clicked() {
                                    self.roots.parents.retain(|r| r != &p);
                                    self.persist(ui);
                                    ui.close_dialog("roots")
                                }
                            });
                        }
                    });
                });
            });
        ui.dialog("forget").title("移出项目").w(425).children(|ui| {
            if let Scope::Project(p) = self.scope.clone() {
                ui.text(brief(&p)).w_fill();
                ui.text("只从清单移出，再次手动添加可以恢复。磁盘文件保持原状。")
                    .w_fill()
                    .muted();
                ui.row().w_fill().justify_end().gap(8).children(|ui| {
                    if ui.button("取消").ghost().clicked() {
                        ui.close_dialog("forget")
                    }
                    if ui.button("移出列表").primary().clicked() {
                        self.roots.projects.retain(|v| v != &p);
                        self.roots.ignored.push(p);
                        self.switch(ui, Scope::All);
                        self.persist(ui);
                        ui.close_dialog("forget")
                    }
                });
            }
        });
    }
}
