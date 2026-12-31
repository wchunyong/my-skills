use super::*;
use batch::{Change, CopyPlan, Record, Target};
use catalog::{AGENTS, CUSTOM, SHARED};
use cpui::Shortcut;
#[derive(Default)]
pub struct Batch {
    pub next: Option<batch::Mode>,
    pub auto: Option<u64>,
    pub expanded: Option<PathBuf>,
    pub marked: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub generation: u64,
    pub preview: Option<Vec<Change>>,
    pub cancel: Arc<AtomicBool>,
    pub results: Vec<Record>,
    pub hint: String,
}
impl Client {
    fn visible(&self) -> Vec<usize> {
        self.rows
            .iter()
            .filter_map(|r| {
                if let Row::Skill(i) = r {
                    Some(*i)
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn mark(&mut self, i: usize, toggle: bool, shift: bool) {
        if shift && let Some(from) = self.batch.anchor.or(self.selected) {
            self.batch.marked = self
                .visible()
                .into_iter()
                .filter(|n| *n >= from.min(i) && *n <= from.max(i))
                .map(|n| self.catalog.skills[n].path.clone())
                .collect();
        } else {
            self.batch.anchor = Some(i);
            if !toggle {
                self.batch.marked.clear()
            }
            let path = self.catalog.skills[i].path.clone();
            if !self.batch.marked.remove(&path) {
                self.batch.marked.insert(path);
            }
        }
    }
    pub fn payload(&self, p: &Path) -> Vec<PathBuf> {
        if !self.batch.marked.contains(p) {
            return vec![p.into()];
        }
        let mut list = self.batch.marked.iter().cloned().collect::<Vec<_>>();
        list.sort();
        list
    }
    pub fn begin(&mut self, ui: &mut Ui, sources: Vec<PathBuf>, target: Option<Target>) {
        let explicit = self.batch.next.take();
        let allow = target.is_some()
            && explicit.is_none()
            && !self.scanning
            && !self.discovery.incomplete
            && !self.filters.effective;
        let agent = target.as_ref().map_or(SHARED, |t| t.agent);
        let owned = self
            .history
            .rows
            .iter()
            .filter(|r| r.state == "成功" && r.item.mode == batch::Mode::Link)
            .map(|r| (r.item.dst.clone(), r.item.src.clone()))
            .collect();
        self.plan = Some(CopyPlan {
            mode: explicit.unwrap_or_default(),
            owned,
            sources,
            targets: target.into_iter().collect(),
            agent,
            ..Default::default()
        });
        self.prepare(ui);
        self.batch.auto = allow.then_some(self.batch.generation);
        ui.open_dialog("copy");
    }
    pub fn prepare(&mut self, ui: &Ui) {
        self.batch.generation += 1;
        let id = self.batch.generation;
        self.batch.preview = None;
        let mut plan = self.plan.clone().unwrap();
        let moving = plan.mode == batch::Mode::Move && !self.discovery.incomplete && !self.scanning;
        let scope = self.scope.clone();
        let roots = self.roots.clone();
        let data = self.catalog.clone();
        self.task(ui).spawn(move || {
            if moving {
                plan.origins = moving::origins(&data, &scope, &roots)
            }
            let mut items = batch::inspect(&plan, &roots);
            explain(&mut items, &data, &plan);
            Update::Preview(id, items)
        });
    }
    pub fn multi_bar(&mut self, ui: &mut Ui) {
        ui.row().w_fill().px(9).h(36).gap(5).children(|ui| {
            let count = self.batch.marked.len();
            if ui
                .button(if count == 0 { "全选" } else { "清除" })
                .ghost()
                .small()
                .clicked()
                || ui.shortcut_pressed(Shortcut::command('a'))
            {
                if count == 0 {
                    self.batch.marked = self
                        .visible()
                        .into_iter()
                        .map(|i| self.catalog.skills[i].path.clone())
                        .collect()
                } else {
                    self.batch.marked.clear()
                }
            }
            ui.text(if count == 0 {
                "⌘ / ⇧ 多选".into()
            } else {
                format!("{count} 项")
            })
            .text_size(12)
            .muted()
            .w_fill()
            .truncate();
            if ui
                .button(self.batch.next.map_or("放置", |m| m.title()))
                .ghost()
                .small()
                .clicked()
            {
                ui.open_dialog("place")
            }
            if (ui
                .button("添加到…")
                .small()
                .outline()
                .disabled(self.copying)
                .clicked()
                || ui.shortcut_pressed(Shortcut::command('d')))
                && !self.copying
            {
                let src: Vec<PathBuf> = if count > 0 {
                    self.batch.marked.iter().cloned().collect()
                } else {
                    self.selected
                        .iter()
                        .map(|i| self.catalog.skills[*i].path.clone())
                        .collect()
                };
                if !src.is_empty() {
                    self.begin(ui, src, None)
                }
            }
        });
    }
    pub fn distribute(&mut self, ui: &mut Ui) {
        ui.dialog("copy").title("分发技能").w(668).children(|ui|{
            let Some(plan)=&mut self.plan else{return};
            let mut places=vec![(0,"个人全局".to_owned())];let mut locations=vec![(None,false)];
            for p in &self.catalog.projects{
                if self.catalog.offline.contains(p){continue}
                for dir in self.locations.get(p).into_iter().flatten(){
                    places.push((places.len(),brief(dir)));locations.push((Some(dir.clone()),false))
                }
            }
            for s in &self.roots.sources{if s.writable{places.push((places.len(),format!("{} · {}",s.label,brief(&s.path))));locations.push((Some(s.path.clone()),true))}}
            let mut changed=false;
            let old=plan.mode;
            ui.segmented(&mut plan.mode).small().children(|g|{
                g.item(batch::Mode::Copy,"独立复制");g.item(batch::Mode::Link,"建立软链接");g.item(batch::Mode::Convert,"链接转副本");g.item(batch::Mode::Move,"移动");
            });
            if old!=plan.mode{plan.overrides.clear();changed=true}
            let agents=[SHARED,0,1,2,3,4,5,6].map(|i|(i,AGENTS[i].name));
            ui.row().w_fill().gap(6).children(|ui|{
                ui.select(&mut plan.pick,&places).w_fill();
                ui.select(&mut plan.agent,&agents).w(160);
                if ui.button("追加目标").outline().clicked()&&let Some((dir,custom))=locations.get(plan.pick){
                    let t=if *custom{let p=dir.clone().unwrap();Target{base:p.clone(),folder:p,agent:CUSTOM}}else{Target::new(dir.as_deref(),plan.agent)};
                    if !plan.targets.contains(&t){plan.targets.push(t);changed=true;}
                }
            });
            let mut remove=None;
            ui.scroll().h(76).w_fill().children(|ui|{ui.column().w_fill().children(|ui|{
                for (i,t) in plan.targets.iter_mut().enumerate(){
                    ui.row().w_fill().gap(4).children(|ui|{
                        if t.agent!=CUSTOM&&ui.select(&mut t.agent,&agents).w(150).changed(){
                            t.folder=catalog::destination(t.agent,if t.base==home(){None}else{Some(&t.base)});changed=true
                        }
                        if matches!(plan.mode,batch::Mode::Copy|batch::Mode::Link){
                            let mut action=plan.overrides.get(&i).copied().unwrap_or(plan.mode);
                            if ui.select(&mut action,&[(batch::Mode::Copy,"副本"),(batch::Mode::Link,"链接")]).w(92).changed(){
                                changed=true;plan.overrides.insert(i,action);
                            }
                        }
                        let path=ui.text(brief(&t.folder)).truncate_middle().w_fill().response();ui.tooltip(&path,brief(&t.folder));
                        if ui.button("移出").small().ghost().clicked(){remove=Some(i)}
                    });
                }
            });});
            if let Some(i)=remove{plan.targets.remove(i);plan.overrides=plan.overrides.drain().filter(|(n,_)|*n!=i).map(|(n,v)|(if n>i{n-1}else{n},v)).collect();changed=true}
            ui.text(match plan.mode{
                batch::Mode::Link=>"修改原件会影响全部引用者。原件被移动、分支切换或换电脑后链接可能失效。",
                batch::Mode::Move=>"仅允许一对一移动。先备份和校验，再撤下独立原入口。存在引用或扫描未完成时请用复制。",
                batch::Mode::Convert=>"选择原链接所在的目标目录。转换后副本独立维护，原件保留。",
                _=>"独立副本保留原件。共享目录可能被多个 Agent 读取。分发到全局前请检查私有资料和项目路径。"
            }).muted().w_fill();
            if changed{plan.retry=None;self.prepare(ui);return}
            let Some(items)=&self.batch.preview else{ui.text("正在检查完整包和实际路径…");return};
            let ready=items.iter().filter(|c|c.ready).count();
            let links=items.iter().filter(|c|c.ready&&c.mode==batch::Mode::Link).count();
            let replacements=items.iter().filter(|c|c.ready&&c.mode==batch::Mode::Replace).count();
            ui.text(format!("{} 项技能 · {} 个目标 · {ready} 次操作（链接 {links} · 替换 {replacements}）· 跳过 {}",plan.sources.len(),plan.targets.len(),items.len()-ready)).font_semibold();
            let mut resolve=None;
            if items.is_empty(){
                ui.list(plan.sources.len()).row_height(28).fill().h(164).show(|ui,i|{ui.text(brief(&plan.sources[i])).w_fill().truncate_middle();});
            }else{
                ui.list(items.len()).row_height(66).fill().h(164).show(|ui,idx|{
                    let item=&items[idx];
                    ui.column().fill().gap(2).children(|ui|{
                    let paths=format!("{} → {}",brief(&item.src),brief(&item.dst));
                    let line=ui.text(&paths).w_fill().truncate_middle().response();ui.tooltip(&line,&paths);
                    ui.row().w_fill().children(|ui|{
                        let hint=ui.text(&item.info).muted().w_fill().truncate().response();ui.tooltip(&hint,&item.info);
                        if item.mode==batch::Mode::Copy&&((!item.ready&&["同名","大小写","争用","其他链接"].iter().any(|s|item.info.contains(s)))||(item.ready&&item.alias.is_empty()&&item.info.contains("同名调用")))&&ui.button("比较与处理").small().outline().clicked(){resolve=Some(idx)}
                    });ui.separator();
                    });
                });
            }
            let mode=plan.mode;let uniform=plan.overrides.is_empty();
            let auto=self.batch.auto.take()==Some(self.batch.generation)&&!self.copying&&!self.scanning&&!ui.key_pressed(cpui::Key::Escape)&&safe_drop(plan,items,&self.catalog);
            if let Some(index)=resolve{
                let id=self.batch.generation;let item=items[index].clone();
                let peer=items.iter().find(|x|x.dst==item.dst&&x.src!=item.src).map(|x|x.src.clone());
                self.conflict=conflict::Conflict{row:Some(index),diff:"正在比较…".into(),..Default::default()};
                self.task(ui).spawn(move||{
                    let previous=package::revision(&item.dst).ok();
                    let diff=if item.ready{"文件可以共存，但调用名可能重复。可另存新名称，或返回保留本次复制。".into()}else if let Some(other)=peer{
                        format!("与另一来源 {} 比较\n{}",brief(&other),package::compare(&item.src,&other).unwrap_or_else(|e|e.to_string()))
                    }else{package::compare(&item.src,&item.dst).unwrap_or_else(|e|e.to_string())};
                    Update::Conflict(id,index,previous,diff)
                });
                ui.close_dialog("copy");ui.open_dialog("conflict");return
            }
            ui.row().w_fill().gap(8).justify_end().children(|ui|{
                if ui.button("取消").ghost().clicked(){ui.close_dialog("copy");return}
                if ui.button(format!("确认{} {ready} 项",if uniform&&replacements==0{mode.title()}else{"执行"})).primary().disabled(ready==0||self.copying).clicked()||auto{
                    let mut items=self.batch.preview.take().unwrap();let prior=self.catalog.clone();let roots=self.roots.clone();
                    self.copying=true;self.batch.cancel=Arc::default();let cancel=self.batch.cancel.clone();
                    self.task(ui).spawn(move||{if mode==batch::Mode::Move||items.iter().any(|i|i.mode==batch::Mode::Replace){moving::recheck(&mut items,roots,&prior)}Update::Finished(batch::execute(&batch::journal(),items,&cancel))});
                    ui.close_dialog("copy");
                }
            });
        });
        ui.dialog("results")
            .title("分发结果 · 文件状态")
            .w(618)
            .children(|ui| {
                ui.text(&self.status).w_fill();
                ui.scroll().h(270).w_fill().children(|ui| {
                    ui.column().w_fill().gap(6).children(|ui| {
                        for r in &self.batch.results {
                            ui.row().w_fill().children(|ui| {
                                ui.text(format!("{} · {}", r.state, brief(&r.item.dst)))
                                    .w_fill()
                                    .selectable();
                                if r.state == "成功"
                                    && !matches!(
                                        r.item.mode,
                                        batch::Mode::Unlink | batch::Mode::Remove
                                    )
                                    && ui.button("定位").small().clicked()
                                {
                                    view::locate(&r.item.dst)
                                }
                            });
                        }
                    });
                });
                ui.row().w_fill().gap(8).justify_end().children(|ui| {
                    if self.plan.is_some()
                        && self
                            .batch
                            .results
                            .iter()
                            .any(|r| r.state.starts_with("失败"))
                        && ui.button("重新检查").outline().clicked()
                    {
                        ui.close_dialog("results");
                        if let Some(plan) = &mut self.plan {
                            plan.retry = Some(
                                self.batch
                                    .results
                                    .iter()
                                    .filter(|r| r.state.starts_with("失败"))
                                    .map(|r| (r.item.src.clone(), r.item.folder.clone()))
                                    .collect(),
                            );
                        }
                        self.prepare(ui);
                        ui.open_dialog("copy")
                    }
                    if self.batch.results.iter().any(|r| r.state == "成功")
                        && ui.button("撤销本批").outline().clicked()
                    {
                        let rows = self
                            .batch
                            .results
                            .iter()
                            .filter(|r| r.state == "成功")
                            .cloned()
                            .collect();
                        ui.close_dialog("results");
                        self.request_undo(ui, rows)
                    }
                    if ui.button("完成").primary().clicked() {
                        ui.close_dialog("results")
                    }
                });
            });
    }
}

impl Client {
    pub fn drop_point(&mut self, ui: &mut Ui, dir: &Path, agent: usize, label: String) {
        let response = ui.button(label).ghost().small().w_fill().response();
        ui.tooltip(
            &response,
            format!(
                "拖入或点击分发到 {}",
                brief(&Target::new(Some(dir), agent).folder)
            ),
        );
        if response.clicked() && !self.copying {
            let sources: Vec<_> = if !self.batch.marked.is_empty() {
                self.batch.marked.iter().cloned().collect()
            } else {
                self.selected
                    .iter()
                    .map(|i| self.catalog.skills[*i].path.clone())
                    .collect()
            };
            if sources.is_empty() {
                self.status = "请先选择技能".into()
            } else {
                self.begin(ui, sources, Some(Target::new(Some(dir), agent)));
                self.batch.auto = None;
            }
        }
        let mut drop = ui.drop_target::<Vec<PathBuf>>(&response);
        if drop.hovered() && !self.copying {
            let t = Target::new(Some(dir), agent);
            self.batch.hint = brief(&t.folder);
            if let Some(src) = drop.drop() {
                self.begin(ui, src, Some(t))
            }
        }
    }
    pub fn shortcuts(&mut self, ui: &mut Ui) -> Option<usize> {
        if ui.shortcut_pressed(Shortcut::command('b')) && self.selected.is_some() {
            ui.open_dialog("compare")
        }
        let down = ui.shortcut_pressed(Shortcut::command('j'))
            || ui.shortcut_pressed(Shortcut::command('j').shift());
        let up = ui.shortcut_pressed(Shortcut::command('k'))
            || ui.shortcut_pressed(Shortcut::command('k').shift());
        if !up && !down {
            return None;
        }
        let visible = self.visible();
        let current = visible
            .iter()
            .position(|i| Some(*i) == self.selected)
            .unwrap_or_default();
        let at = if down {
            (current + 1).min(visible.len().saturating_sub(1))
        } else {
            current.saturating_sub(1)
        };
        let next = *visible.get(at)?;
        if self.batch.anchor.is_none() {
            self.batch.anchor = self.selected
        }
        self.mark(next, false, ui.input().shift);
        self.select(ui, next, false);
        self.rows
            .iter()
            .position(|r| matches!(r,Row::Skill(i) if *i==next))
    }
    pub fn placement_ui(&mut self, ui: &mut Ui) {
        ui.dialog("place")
            .title("选择操作后放置")
            .w(450)
            .children(|ui| {
                ui.text("仅对下一次拖拽生效。松手后显示完整预览。")
                    .w_fill()
                    .muted();
                for mode in [
                    batch::Mode::Copy,
                    batch::Mode::Link,
                    batch::Mode::Move,
                    batch::Mode::Convert,
                ] {
                    if ui.button(mode.title()).outline().w_fill().clicked() {
                        self.batch.next = Some(mode);
                        ui.close_dialog("place")
                    }
                }
            });
    }
}
pub fn safe_drop(plan: &CopyPlan, items: &[Change], catalog: &Catalog) -> bool {
    let ([item], [target]) = (items, plan.targets.as_slice()) else {
        return false;
    };
    if !item.ready
        || plan.mode != batch::Mode::Copy
        || !(2..=6).contains(&target.agent)
        || item.dst.parent() != Some(&target.folder)
        || !target.folder.is_dir()
        || target.folder.canonicalize().as_ref().ok() != Some(&target.folder)
    {
        return false;
    }
    let Some(skill) = catalog.skills.iter().find(|s| s.path == item.src) else {
        return false;
    };
    if skill.entries.len() != 1 || skill.linked() || skill.entries[0].agent >= catalog::MANAGED {
        return false;
    }
    let same = if target.base == home() {
        skill.entries[0].project.is_none()
    } else {
        skill.entries[0].location().as_ref() == Some(&target.base)
    };
    same && !catalog.skills.iter().any(|s| {
        s.title == skill.title
            && s.entries
                .iter()
                .any(|e| availability::accepts(target.agent, e.agent))
    }) && !catalog.skills.iter().flat_map(|s| &s.entries).any(|e| {
        e.linked
            && e.path
                .parent()
                .is_some_and(|p| p.canonicalize().is_ok_and(|d| d == target.folder))
    })
}
pub fn explain(items: &mut [Change], data: &Catalog, plan: &CopyPlan) {
    for item in items.iter_mut().filter(|c| c.ready) {
        let Some(source) = data.skills.iter().find(|s| s.path == item.src) else {
            item.ready = false;
            item.info = "来源不再可用".into();
            continue;
        };
        if source
            .entries
            .iter()
            .all(|e| e.project.as_ref().is_some_and(|p| data.offline.contains(p)))
        {
            item.ready = false;
            item.info = "来源离线".into();
            continue;
        }
        if let Some(t) = plan.targets.iter().find(|t| t.folder == item.folder) {
            let a = if item
                .dst
                .parent()
                .is_some_and(|p| p.ends_with(".agents/skills"))
            {
                SHARED
            } else {
                t.agent
            };
            let readers = AGENTS[..SHARED]
                .iter()
                .enumerate()
                .filter(|(i, _)| availability::accepts(*i, a))
                .map(|(_, a)| a.name)
                .collect::<Vec<_>>();
            if !readers.is_empty() {
                item.info
                    .push_str(&format!(" · 可能读取 {}", readers.join("、")))
            }
            if t.base != home()
                && source
                    .entries
                    .iter()
                    .any(|e| e.project.is_none() && availability::accepts(t.agent, e.agent))
            {
                item.info
                    .push_str(" · 预计已从全局继承，继续将另存项目入口")
            }
            if data.skills.iter().any(|s| {
                s.title == source.title
                    && s.path != item.src
                    && s.entries.iter().any(|e| {
                        availability::accepts(t.agent, e.agent)
                            && (e.project.is_none()
                                || e.project.as_ref().is_some_and(|p| t.base.starts_with(p)))
                    })
            }) {
                item.info.push_str(" · 已有同名调用，请核对优先级")
            }
        }
    }
}
