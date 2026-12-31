use super::*;
use cpui::FileDialog;
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Source {
    pub label: String,
    pub path: PathBuf,
    pub relative: String,
    pub writable: bool,
}
pub fn relative_ok(s: &str) -> bool {
    !s.is_empty()
        && Path::new(s)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        && !s
            .split('/')
            .any(|n| matches!(n, ".git" | ".my-skills" | "node_modules"))
}
impl Client {
    pub fn sources_ui(&mut self, ui: &mut Ui) {
        if let Some([p]) = ui.file_dialog_result("extra") {
            self.extra = Source {
                label: name(p),
                path: p.canonicalize().unwrap_or_else(|_| p.clone()),
                ..Default::default()
            };
            self.sample = "检查入口…".into();
            let root = self.extra.path.clone();
            self.task(ui).spawn(move || {
                let msg = match std::fs::read_dir(&root) {
                    Err(e) => format!("无法预览 · {e}"),
                    Ok(items) => {
                        let samples = items
                            .flatten()
                            .filter(|e| {
                                e.file_type().is_ok_and(|t| t.is_dir())
                                    && e.path().join("SKILL.md").is_file()
                            })
                            .take(3)
                            .map(|e| name(&e.path()))
                            .collect::<Vec<_>>();
                        if samples.is_empty() {
                            "第一层没有标准包".into()
                        } else {
                            format!("样例 · {}", samples.join("、"))
                        }
                    }
                };
                Update::Sample(root, msg)
            });
            ui.open_dialog("extra");
        }
        ui.dialog("extra")
            .title("添加技能来源")
            .w(510)
            .children(|ui| {
                ui.text(brief(&self.extra.path)).w_fill().selectable();
                ui.text(&self.sample).muted().w_fill();
                if self.catalog.skills.iter().any(|s| {
                    s.entries
                        .iter()
                        .any(|e| e.path.starts_with(&self.extra.path))
                }) {
                    ui.text("与已有来源重叠，按真实路径合并显示").w_fill();
                }
                ui.text_input(&mut self.extra.label)
                    .placeholder("来源名称")
                    .w_fill();
                ui.text_input(&mut self.extra.relative)
                    .placeholder("可选的项目相对目录，例如 .agent/skills")
                    .w_fill();
                ui.checkbox(&mut self.extra.writable, "允许向此个人目录复制新技能");
                let valid = !self.extra.label.trim().is_empty()
                    && !self.roots.blocks(&self.extra.path)
                    && self.extra.path.parent().is_some()
                    && !self.extra.path.starts_with(home().join(".my-skills"))
                    && (!self.extra.writable || !managed(&self.extra.path))
                    && (self.extra.relative.is_empty() || relative_ok(&self.extra.relative))
                    && self.extra.path.is_dir()
                    && self.extra.path != home()
                    && !self
                        .roots
                        .sources
                        .iter()
                        .any(|s| s.label == self.extra.label || s.path == self.extra.path);
                if !valid {
                    ui.text("请检查名称、重复目录或相对路径").muted();
                }
                if ui.button("保存来源").disabled(!valid).primary().clicked() {
                    self.roots.sources.push(std::mem::take(&mut self.extra));
                    self.persist(ui);
                    ui.close_dialog("extra")
                }
            });
    }
    pub fn manage_sources(&mut self, ui: &mut Ui) {
        if ui.button("添加自定义技能目录…").outline().clicked() {
            ui.show_file_dialog("extra", FileDialog::open_folder());
            ui.close_dialog("roots")
        }
        for s in self.roots.sources.clone() {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text(format!(
                    "{} · {} · {}",
                    s.label,
                    brief(&s.path),
                    if s.writable { "可复制" } else { "只读" }
                ))
                .w_fill()
                .truncate_middle();
                if ui.button("移出").small().clicked() {
                    self.roots.sources.retain(|x| x.path != s.path);
                    self.persist(ui);
                    ui.close_dialog("roots")
                }
            });
        }
    }
}

pub fn managed(p: &Path) -> bool {
    [
        ".codex/skills/.system",
        ".codex/plugins",
        ".claude/plugins",
        ".my-skills",
        ".skills-manager",
        ".workbuddy",
        ".workbuddy-ai",
        ".openclaw",
    ]
    .iter()
    .any(|r| p.starts_with(home().join(r)))
        || p.starts_with("/etc/codex")
        || p.starts_with("/private/etc/codex")
}
