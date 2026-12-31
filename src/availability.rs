use super::*;
use catalog::{AGENTS, Entry, SHARED, Skill};
#[derive(Default, Clone, PartialEq)]
pub struct Filter {
    pub effective: bool,
    pub agent: Option<usize>,
    pub cwd: Option<PathBuf>,
    pub source: u8,
    pub kind: u8,
    pub state: u8,
}
pub fn accepts(i: usize, a: usize) -> bool {
    i == a || (a == SHARED && AGENTS[i].shared) || (i == 2 && a == 1)
}
impl Filter {
    fn entry(&self, e: &Entry, scope: &Scope, boundary: bool) -> bool {
        if !self.agent.is_none_or(|i| accepts(i, e.agent)) {
            return false;
        }
        if !match self.source {
            1 => e.project.is_none() && e.agent < catalog::MANAGED,
            2 => e.project.is_some(),
            3 => e.agent == SHARED,
            4 => e.agent >= catalog::MANAGED,
            _ => true,
        } {
            return false;
        }
        if (self.kind == 1 && e.linked) || (self.kind == 2 && !e.linked) {
            return false;
        }
        if self.effective
            && let Scope::Project(p) = scope
        {
            let cwd = self.cwd.as_ref().unwrap_or(p);
            return e.project.is_none()
                || e.location().is_some_and(|d| {
                    cwd.starts_with(d)
                        && (e.project.as_ref() == Some(p)
                            || self.agent == Some(2)
                            || e.project
                                .as_ref()
                                .is_some_and(|parent| p.starts_with(parent) && !boundary))
                });
        }
        e.matches(scope)
    }
    fn priority(&self, e: &Entry) -> u8 {
        let local = u8::from(e.project.is_some());
        match self.agent {
            Some(1) => 1 - local,
            Some(2) => 2 * u8::from(e.agent == 2) + local,
            Some(4) => 2 * local + u8::from(e.agent == SHARED),
            Some(6) => 2 * local + u8::from(e.agent == 6),
            _ => 0,
        }
    }
    pub fn classify(&self, data: &Catalog, scope: &Scope) -> HashMap<usize, (u8, String)> {
        let mut best: HashMap<String, u8> = HashMap::new();
        let mut entries = vec![];
        let mut all = self.clone();
        all.source = 0;
        all.kind = 0;
        for (i, s) in data.skills.iter().enumerate() {
            let Some(e) = s
                .entries
                .iter()
                .filter(|e| {
                    all.entry(
                        e,
                        scope,
                        matches!(scope,Scope::Project(p) if data.boundaries.contains(p)),
                    )
                })
                .max_by_key(|e| self.priority(e))
            else {
                continue;
            };
            let key = if matches!(self.agent, Some(1 | 2)) {
                name(&e.path)
            } else {
                s.title.clone()
            };
            let rank = self.priority(e);
            best.entry(key.clone())
                .and_modify(|r| *r = (*r).max(rank))
                .or_insert(rank);
            entries.push((i, e, key, rank));
        }
        entries
            .into_iter()
            .map(|(i, e, key, rank)| {
                let (status, reason) =
                    if e.project.as_ref().is_some_and(|p| data.offline.contains(p)) {
                        (3, "离线，无法判断")
                    } else if rank < best[&key] {
                        (2, "同名项优先级更高")
                    } else {
                        match self.agent {
                            Some(0) if e.agent == 0 => (3, "兼容路径依赖配置层"),
                            Some(0) => (1, "按工作目录向上查找，同名可能并列"),
                            Some(1) => (1, "普通同名调用个人优先"),
                            Some(2) if e.agent == 2 => (1, "原生同 ID 项按注册顺序覆盖"),
                            Some(2) => (3, "兼容来源需核对注册顺序"),
                            Some(3) => (1, "同名保留先发现项，顺序需核实"),
                            Some(4) => (1, "工作区优先，同层共享优先"),
                            Some(5) => (1, "按默认用户与项目路径推断"),
                            Some(6) => (1, "项目优先，同层原生目录优先"),
                            _ => (3, "缺少版本或工作区配置"),
                        }
                    };
                (
                    i,
                    (
                        status,
                        format!(
                            "{} · {} · {}",
                            ["", "预计可用", "可能被遮蔽", "未知"][status as usize],
                            reason,
                            brief(&e.path)
                        ),
                    ),
                )
            })
            .collect()
    }
    pub fn matches(
        &self,
        i: usize,
        s: &Skill,
        scope: &Scope,
        states: &HashMap<usize, (u8, String)>,
        dup: bool,
    ) -> bool {
        *scope != Scope::Issues
            && (self.kind != 3 || dup)
            && (!self.effective
                || self.state == 0 && states.contains_key(&i)
                || states.get(&i).is_some_and(|x| x.0 == self.state))
            && s.entries.iter().any(|e| self.entry(e, scope, false))
    }
}
impl Client {
    pub fn filters(&mut self, ui: &mut Ui) {
        let count = self
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Skill(_)))
            .count();
        ui.dialog("filters")
            .title("筛选技能")
            .w(460)
            .children(|ui| {
                let old = self.filters.clone();
                if let Scope::Project(p) = &self.scope {
                    if ui
                        .checkbox(&mut self.filters.effective, "此处可用 · 包含继承的全局技能")
                        .changed()
                        && self.filters.effective
                        && self.filters.agent.is_none()
                    {
                        self.filters.agent = Some(0)
                    }
                    if self.filters.effective {
                        let dirs = self
                            .catalog
                            .locations(p)
                            .into_iter()
                            .map(|d| {
                                if d == *p {
                                    (None, "项目根目录".into())
                                } else {
                                    (Some(d.clone()), brief(&d))
                                }
                            })
                            .collect::<Vec<_>>();
                        ui.select(&mut self.filters.cwd, &dirs).w_fill();
                        ui.select(
                            &mut self.filters.state,
                            &[
                                (0, "全部判断"),
                                (1, "预计可用"),
                                (2, "可能被遮蔽"),
                                (3, "未知"),
                            ],
                        )
                        .w_fill();
                        ui.text("按默认规则估算。未验证版本、禁用、信任设置或授权外的上级目录。")
                            .muted()
                            .w_fill();
                    }
                }
                let mut agents: Vec<_> = AGENTS[..SHARED]
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (Some(i), a.name))
                    .collect();
                if !self.filters.effective {
                    agents.insert(0, (None, "全部 Agent"))
                }
                ui.select(&mut self.filters.agent, &agents).w_fill();
                ui.select(
                    &mut self.filters.source,
                    &[
                        (0, "全部来源"),
                        (1, "全局"),
                        (2, "项目"),
                        (3, "共享目录"),
                        (4, "托管与自定义"),
                    ],
                )
                .w_fill();
                ui.select(
                    &mut self.filters.kind,
                    &[
                        (0, "全部类型"),
                        (1, "独立目录"),
                        (2, "链接"),
                        (3, "有同名副本"),
                    ],
                )
                .w_fill();
                ui.row().gap(8).children(|ui| {
                    if ui.button("清除").outline().clicked() {
                        self.filters = Default::default();
                        self.query.clear();
                        self.filter(ui)
                    }
                    if ui.button(format!("查看 {count} 项")).primary().clicked() {
                        ui.close_dialog("filters")
                    }
                });
                if old != self.filters {
                    self.filter(ui)
                }
            });
    }
}
