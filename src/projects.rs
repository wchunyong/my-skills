use super::*;
use catalog::{AGENTS, Entry};
use cpui::FileDialog;
use std::fs;

impl Roots {
    pub fn permits(&self, p: &Path) -> bool {
        !self.blocks(p)
            && !self.ignored.iter().any(|i| p.starts_with(i))
            && self.projects.iter().chain(&self.parents).any(|root| {
                p.starts_with(root) && !(root.parent().is_none() && p.starts_with("/Volumes"))
            })
    }
    pub fn remember(&mut self, data: &Catalog) {
        self.known = data
            .projects
            .iter()
            .filter(|p| self.permits(p))
            .cloned()
            .collect();
    }
}
impl Entry {
    pub fn location(&self) -> Option<PathBuf> {
        let project = self.project.as_ref()?;
        let relative = AGENTS[self.agent].local;
        if relative.is_empty() {
            return None;
        }
        let root = self.path.ancestors().find(|p| p.ends_with(relative))?;
        let dir = root
            .ancestors()
            .nth(Path::new(relative).components().count())?;
        dir.starts_with(project).then(|| dir.into())
    }
}
impl Catalog {
    pub fn location_map(&self) -> HashMap<PathBuf, Vec<PathBuf>> {
        let mut map: HashMap<_, _> = self
            .projects
            .iter()
            .map(|p| (p.clone(), vec![p.clone()]))
            .collect();
        for e in self.skills.iter().flat_map(|s| &s.entries) {
            if let Some(p) = &e.project
                && let Some(d) = e.location()
                && d != *p
            {
                map.entry(p.clone()).or_default().push(d);
            }
        }
        for dirs in map.values_mut() {
            dirs.sort();
            dirs.dedup();
        }
        map
    }
    pub fn locations(&self, p: &Path) -> Vec<PathBuf> {
        let mut locations = vec![p.to_owned()];
        locations.extend(
            self.skills
                .iter()
                .flat_map(|s| &s.entries)
                .filter(|e| e.project.as_deref() == Some(p))
                .filter_map(Entry::location),
        );
        locations.sort();
        locations.dedup();
        locations
    }
    pub fn retain_offline(&mut self, old: &Self, roots: &Roots) {
        if self.offline.is_empty() {
            return;
        }
        let mut previous = Self::default();
        for skill in &old.skills {
            let entries: Vec<_> = skill
                .entries
                .iter()
                .filter(|e| {
                    e.project
                        .as_ref()
                        .is_some_and(|p| self.offline.contains(p) && roots.permits(p))
                        && !roots.blocks(&e.path)
                        && !roots.blocks(&skill.path)
                })
                .cloned()
                .collect();
            if !entries.is_empty() {
                previous.skills.push(catalog::Skill {
                    entries,
                    ..skill.clone()
                })
            }
        }
        previous.agents = self.agents.clone();
        previous.detected = self.detected.clone();
        previous.candidates = self.candidates.clone();
        previous.issues = self.issues.clone();
        previous.skipped = self.skipped;
        self.merge(previous);
    }
}
#[derive(Default)]
pub struct ProjectDialog {
    association: Option<PathBuf>,
    relink: Option<(PathBuf, PathBuf, Vec<String>)>,
}
impl Client {
    pub fn project_ui(&mut self, ui: &mut Ui) {
        if let Some([next]) = ui.file_dialog_result("relink")
            && let Scope::Project(old) = &self.scope
            && let Ok(next) = next.canonicalize()
        {
            if next == home() || next.parent().is_none() || self.roots.blocks(&next) || next == *old
            {
                self.status = "请选择新的、未排除的项目位置".into()
            } else {
                let hits = self
                    .catalog
                    .skills
                    .iter()
                    .flat_map(|s| &s.entries)
                    .filter_map(|e| e.path.strip_prefix(old).ok())
                    .filter(|rel| next.join(rel).join("SKILL.md").is_file())
                    .map(brief)
                    .collect();
                self.projects_ui.relink = Some((old.clone(), next, hits));
                ui.open_dialog("relink")
            }
        }
        ui.dialog("relink").title("确认重新关联").w(540).children(|ui|{
            if let Some((old,next,hits))=&self.projects_ui.relink{
                ui.text(format!("{} → {}",brief(old),brief(next))).w_fill();
                ui.text(format!("匹配 {} 个原有相对路径，未验证内容一致。仅变更分组，不移动文件或改写链接。",hits.len())).w_fill().muted();
                for item in hits.iter().take(4){ui.text(item).w_fill();}
                if ui.button("确认新项目位置").primary().clicked(){
                    let (old,next,_) = self.projects_ui.relink.take().unwrap();
                    self.roots.projects.retain(|p|p!=&old);self.roots.ignored.push(old);
                    self.projects(ui,next,false);ui.close_dialog("relink")
                }
            }
        });
        ui.dialog("project")
            .title("项目归属")
            .w(530)
            .children(|ui| {
                if let Scope::Project(p) = self.scope.clone() {
                    ui.text(brief(&p)).w_fill().selectable();
                    ui.text(if self.catalog.offline.contains(&p) {
                        "离线 · 保留上次清单，暂停写入"
                    } else {
                        "仅判断授权范围内的入口，上级范围未检查。独立分组不改变 Agent 规则。"
                    })
                    .muted()
                    .w_fill();
                    ui.row().gap(6).children(|ui| {
                        if ui.button("定位").outline().clicked() {
                            crate::view::locate(&p)
                        }
                        if ui.button("重新关联…").outline().clicked() {
                            ui.close_dialog("project");
                            ui.show_file_dialog("relink", FileDialog::open_folder())
                        }
                        if self.roots.projects.contains(&p)
                            && self.roots.parents.iter().any(|r| p.starts_with(r))
                            && ui.button("恢复自动归属").outline().clicked()
                        {
                            self.roots.projects.retain(|v| *v != p);
                            self.roots.known.retain(|v| *v != p);
                            self.persist(ui);
                            ui.close_dialog("project")
                        }
                    });
                    ui.scroll().w_fill().h(170).children(|ui| {
                        ui.column().w_fill().children(|ui| {
                            for sub in self.catalog.locations(&p).into_iter().skip(1) {
                                ui.row().w_fill().children(|ui| {
                                    ui.text(brief(&sub)).w_fill().truncate_middle();
                                    if ui.button("单独列为项目").small().clicked() {
                                        self.projects(ui, sub, false);
                                        ui.close_dialog("project")
                                    }
                                });
                            }
                        });
                    });
                }
            });
        ui.dialog("candidates")
            .title("候选技能与忽略记录")
            .w(600)
            .children(|ui| {
                let mut choices = vec![(None, "独立技能库".into())];
                choices.extend(
                    self.catalog
                        .projects
                        .iter()
                        .filter(|p| !self.catalog.offline.contains(*p))
                        .map(|p| (Some(p.clone()), format!("关联到 {}", brief(p)))),
                );
                if !choices.iter().any(|v| v.0 == self.projects_ui.association) {
                    self.projects_ui.association = None
                }
                ui.select(&mut self.projects_ui.association, &choices)
                    .w_fill();
                ui.text("关联只记录归属，不能证明客户端会读取此技能。")
                    .w_fill()
                    .muted();
                ui.scroll().h(285).w_fill().children(|ui| {
                    ui.column().w_fill().gap(8).children(|ui| {
                        for path in self.catalog.candidates.clone() {
                            ui.key(&path, |ui| {
                                ui.row().w_fill().gap(5).children(|ui| {
                                    ui.text(brief(&path))
                                        .w_fill()
                                        .truncate_middle()
                                        .selectable();
                                    if ui.button("收录").small().clicked() {
                                        self.roots.associated.insert(
                                            path.clone(),
                                            self.projects_ui.association.clone(),
                                        );
                                        self.persist(ui);
                                        ui.close_dialog("candidates")
                                    }
                                    if ui.button("忽略").small().ghost().clicked() {
                                        self.roots.ignored.push(path.clone());
                                        self.persist(ui);
                                        ui.close_dialog("candidates")
                                    }
                                });
                            });
                        }
                        for path in self.roots.ignored.clone() {
                            ui.row().w_fill().children(|ui| {
                                ui.text(format!("忽略 · {}", brief(&path)))
                                    .w_fill()
                                    .truncate_middle();
                                if ui.button("恢复").small().clicked() {
                                    self.roots.ignored.retain(|p| p != &path);
                                    self.persist(ui);
                                    ui.close_dialog("candidates")
                                }
                            });
                        }
                        for path in self.roots.associated.keys().cloned().collect::<Vec<_>>() {
                            ui.row().w_fill().children(|ui| {
                                ui.text(format!("已收录 · {}", brief(&path)))
                                    .w_fill()
                                    .truncate_middle();
                                if ui.button("解除关联").small().clicked() {
                                    self.roots.associated.remove(&path);
                                    self.persist(ui);
                                    ui.close_dialog("candidates")
                                }
                            });
                        }
                    });
                });
            });
    }
}
pub fn offline(p: &Path) -> bool {
    !p.canonicalize().is_ok_and(|q| q == p) || fs::read_dir(p).is_err()
}
