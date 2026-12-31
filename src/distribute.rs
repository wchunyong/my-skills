use super::*;
use batch::{Change, CopyPlan, Record, Target};
use catalog::{AGENTS, CUSTOM, SHARED};
use cpui::Shortcut;
#[derive(Default)]
pub struct Batch {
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
        let agent = target.as_ref().map_or(SHARED, |t| t.agent);
        let owned = self
            .history
            .rows
            .iter()
            .filter(|r| r.state == "成功" && r.item.mode == batch::Mode::Link)
            .map(|r| (r.item.dst.clone(), r.item.src.clone()))
            .collect();
        self.plan = Some(CopyPlan {
            owned,
            sources,
            targets: target.into_iter().collect(),
            agent,
            ..Default::default()
        });
        self.prepare(ui);
        ui.open_dialog("copy");
    }
    pub fn prepare(&mut self, ui: &Ui) {
        self.batch.generation += 1;
        let id = self.batch.generation;
        self.batch.preview = None;
        let mut plan = self.plan.clone().unwrap();
        if plan.mode == batch::Mode::Move && !self.discovery.incomplete && !self.scanning {
            plan.origins = moving::origins(&self.catalog, &self.scope, &self.roots)
        }
        let roots = self.roots.clone();
        self.task(ui)
            .spawn(move || Update::Preview(id, batch::inspect(&plan, &roots)));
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
                for dir in self.catalog.locations(p){
                    places.push((places.len(),brief(&dir)));locations.push((Some(dir),false))
                }
            }
            for s in &self.roots.sources{if s.writable{places.push((places.len(),format!("{} · {}",s.label,brief(&s.path))));locations.push((Some(s.path.clone()),true))}}
            let mut changed=false;
            let old=plan.mode;
            ui.segmented(&mut plan.mode).small().children(|g|{
                g.item(batch::Mode::Copy,"独立复制");g.item(batch::Mode::Link,"建立软链接");g.item(batch::Mode::Convert,"链接转副本");g.item(batch::Mode::Move,"移动");
            });
            changed|=old!=plan.mode;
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
                for (i,t) in plan.targets.iter().enumerate(){
                    ui.row().w_fill().gap(4).children(|ui|{
                        ui.text(format!("{} · {}",AGENTS[t.agent].name,brief(&t.folder))).truncate_middle().w_fill();
                        if ui.button("移出").small().ghost().clicked(){remove=Some(i)}
                    });
                }
            });});
            if let Some(i)=remove{plan.targets.remove(i);changed=true}
            ui.text(match plan.mode{
                batch::Mode::Link=>"修改原件会影响全部引用者。原件被移动、分支切换或换电脑后链接可能失效。",
                batch::Mode::Move=>"仅允许一对一移动。先备份和校验，再撤下独立原入口。存在引用或扫描未完成时请用复制。",
                batch::Mode::Convert=>"选择原链接所在的目标目录。转换后副本独立维护，原件保留。",
                _=>"独立副本保留原件。共享目录可能被多个 Agent 读取。分发到全局前请检查私有资料和项目路径。"
            }).muted().w_fill();
            if changed{self.prepare(ui);return}
            let Some(items)=&self.batch.preview else{ui.text("正在检查完整包和实际路径…");return};
            let ready=items.iter().filter(|c|c.ready).count();
            ui.text(format!("{} 项技能 · {} 个目标 · {} 次写入 · {} 项跳过",plan.sources.len(),plan.targets.len(),ready,items.len()-ready)).font_semibold();
            let mut resolve=None;ui.scroll().h(186).w_fill().children(|ui|{ui.column().w_fill().gap(5).children(|ui|{
                if items.is_empty(){for p in &plan.sources{ui.text(brief(p)).w_fill().truncate_middle();}}
                for (idx,item) in items.iter().enumerate(){
                    ui.text(format!("{}  →  {}",brief(&item.src),brief(&item.dst))).w_fill().selectable();
                    ui.row().w_fill().children(|ui|{ui.text(&item.info).muted().w_fill();
                        if plan.mode==batch::Mode::Copy&&!item.ready&&["同名","大小写","争用","其他链接"].iter().any(|s|item.info.contains(s))&&ui.button("比较与处理").small().outline().clicked(){resolve=Some(idx)}
                    });ui.separator();
                }
            });});
            let mode=plan.mode;
            if let Some(index)=resolve{
                let id=self.batch.generation;let item=items[index].clone();
                self.conflict=conflict::Conflict{row:Some(index),diff:"正在比较…".into(),..Default::default()};
                self.task(ui).spawn(move||{
                    let previous=package::revision(&item.dst).ok();
                    let diff=package::compare(&item.src,&item.dst).unwrap_or_else(|e|e.to_string());
                    Update::Conflict(id,index,previous,diff)
                });
                ui.close_dialog("copy");ui.open_dialog("conflict");return
            }
            ui.row().w_fill().gap(8).justify_end().children(|ui|{
                if ui.button("取消").ghost().clicked(){ui.close_dialog("copy")}
                if ui.button(format!("确认{} {ready} 项",mode.title())).primary().disabled(ready==0||self.copying).clicked(){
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
