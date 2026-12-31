mod availability;
mod batch;
mod catalog;
mod conflict;
mod discovery;
mod distribute;
mod history;
mod links;
mod moving;
mod package;
mod projects;
mod reader;
mod recovery;
mod refresh;
mod removal;
mod sources;
mod transfer;
mod view;
use catalog::{Catalog, Roots, Scope, brief, home, name};
use cpui::{App, Appearance, Color, Options, Theme, Ui, Waker};
use reader::{Document, FileRow};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

enum Update {
    HistoryDiff(String),
    Removal(u64, Result<batch::Change, String>),
    Conflict(u64, usize, Option<String>, String),
    History(Vec<batch::Record>),
    Undone(String),
    Diff(u64, String),
    Watch(u64, PathBuf, u64),
    Sample(PathBuf, String),
    Progress(u64, String, Option<Catalog>),
    Scan(u64, Catalog),
    Tree(u64, PathBuf, Result<Vec<FileRow>, String>),
    File(u64, Result<Document, String>),
    Preview(u64, Vec<batch::Change>),
    Finished(Vec<batch::Record>),
}
struct Task {
    tx: Sender<Update>,
    wake: Waker,
}
impl Task {
    fn spawn(&self, f: impl FnOnce() -> Update + Send + 'static) {
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            if tx.send(f()).is_ok() {
                wake.wake()
            }
        });
    }
}
#[derive(Clone)]
enum Row {
    Skill(usize),
    File(FileRow, usize),
}
use batch::CopyPlan;
struct Client {
    removal: Option<Result<batch::Change, String>>,
    conflict: conflict::Conflict,
    history: history::History,
    batch: distribute::Batch,
    diff: package::Diff,
    filters: availability::Filter,
    states: HashMap<usize, (u8, String)>,
    watch: refresh::Watch,
    projects_ui: projects::ProjectDialog,
    discovery: discovery::Discovery,
    sample: String,
    extra: sources::Source,
    roots: Roots,
    catalog: Catalog,
    scope: Scope,
    query: String,
    rows: Vec<Row>,
    counts: HashMap<Scope, usize>,
    project_names: HashSet<String>,
    locations: HashMap<PathBuf, Vec<PathBuf>>,
    selected: Option<usize>,
    file: PathBuf,
    tree: HashMap<PathBuf, Vec<FileRow>>,
    expanded: HashSet<PathBuf>,
    doc: Option<Document>,
    error: String,
    raw: bool,
    loading: bool,
    scanning: bool,
    status: String,
    left: f32,
    middle: f32,
    started: bool,
    scan_id: u64,
    tree_id: u64,
    file_id: u64,
    stop: Arc<AtomicBool>,
    rx: Receiver<Update>,
    tx: Sender<Update>,
    plan: Option<CopyPlan>,
    copying: bool,
}
impl Client {
    fn new(roots: Roots) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            filters: Default::default(),
            states: Default::default(),
            history: Default::default(),
            batch: Default::default(),
            conflict: Default::default(),
            removal: None,
            diff: Default::default(),
            watch: Default::default(),
            projects_ui: Default::default(),
            discovery: Default::default(),
            sample: String::new(),
            extra: Default::default(),
            roots,
            catalog: Catalog::default(),
            scope: Scope::All,
            query: String::new(),
            rows: vec![],
            counts: HashMap::new(),
            project_names: Default::default(),
            locations: Default::default(),
            selected: None,
            file: PathBuf::new(),
            tree: HashMap::new(),
            expanded: HashSet::new(),
            doc: None,
            error: String::new(),
            raw: false,
            loading: false,
            scanning: false,
            status: String::new(),
            started: false,
            left: 222.,
            middle: 317.,
            scan_id: 0,
            tree_id: 0,
            file_id: 0,
            stop: Arc::default(),
            tx,
            rx,
            plan: None,
            copying: false,
        }
    }
    fn task(&self, ui: &Ui) -> Task {
        Task {
            tx: self.tx.clone(),
            wake: ui.waker(),
        }
    }
    fn rescan(&mut self, ui: &Ui) {
        self.roots.incomplete = false;
        self.scan_roots(ui, self.roots.clone())
    }
    fn scan_roots(&mut self, ui: &Ui, roots: Roots) {
        self.watch.stamp = None;
        self.watch.last = None;
        self.watch.busy = false;
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        self.scan_id += 1;
        let id = self.scan_id;
        let stop = self.stop.clone();
        self.scanning = true;
        self.discovery.paused = Arc::default();
        self.discovery.progress = "正在检查技能位置…".into();
        self.discovery.before = self.catalog.projects.iter().cloned().collect();
        let paused = self.discovery.paused.clone();
        let task = self.task(ui);
        self.task(ui).spawn(move || {
            Update::Scan(
                id,
                catalog::discover(&home(), &roots, &stop, &paused, &mut |msg, c| {
                    if task.tx.send(Update::Progress(id, msg, c)).is_ok() {
                        task.wake.wake()
                    }
                }),
            )
        });
    }
    fn projects(&mut self, ui: &Ui, p: PathBuf, parent: bool) {
        let Ok(p) = p.canonicalize() else {
            self.status = "目录不可访问".into();
            return;
        };
        if !p.is_dir()
            || self.roots.blocks(&p)
            || (!parent && (p == home() || p.parent().is_none()))
        {
            self.status = "请选择独立的项目文件夹".into();
            return;
        }
        self.roots.ignored.retain(|i| i != &p);
        let list = if parent {
            &mut self.roots.parents
        } else {
            &mut self.roots.projects
        };
        if !list.contains(&p) {
            list.push(p.clone())
        }
        self.status = if parent {
            format!("扫描范围  {}", brief(&p))
        } else {
            self.filters = Default::default();
            self.scope = Scope::Project(p);
            self.query.clear();
            self.clear();
            self.rebuild();
            "项目已添加".into()
        };
        self.extend(ui);
    }
    fn extend(&mut self, ui: &Ui) {
        if let Err(e) = self.roots.save() {
            self.status = e.to_string()
        }
        self.rescan(ui)
    }
    fn persist(&mut self, ui: &Ui) {
        self.batch.cancel.store(true, Ordering::Relaxed);
        self.clear();
        self.catalog = Catalog::default();
        self.recount();
        self.rebuild();
        let generation = self.batch.generation + 1;
        self.batch = distribute::Batch {
            generation,
            ..Default::default()
        };
        self.removal = None;
        self.plan = None;
        refresh::forget_cache();
        self.roots.known.retain(|p| !self.roots.ignored.contains(p));
        if let Err(e) = self.roots.save() {
            self.status = format!("无法保存项目列表 · {e}")
        }
        self.rescan(ui)
    }
    fn clear(&mut self) {
        self.diff.generation += 1;
        self.diff.other = None;
        self.diff.output.clear();
        self.file_id += 1;
        self.tree_id += 1;
        self.selected = None;
        self.doc = None;
        self.file.clear();
        self.expanded.clear();
        self.tree.clear();
        self.error.clear();
        self.loading = false;
        self.raw = false
    }
    fn load(&mut self, ui: &Ui, p: PathBuf) {
        self.watch.stamp = None;
        self.file = p.clone();
        self.file_id += 1;
        let id = self.file_id;
        self.error.clear();
        self.raw = false;
        self.doc = None;
        self.loading = true;
        let root = self.catalog.skills[self.selected.unwrap()].path.clone();
        self.task(ui)
            .spawn(move || Update::File(id, reader::load(&root, &p).map_err(|e| e.to_string())));
    }
    fn expand(&mut self, ui: &Ui, p: PathBuf) {
        if !self.expanded.remove(&p) {
            self.expanded.insert(p.clone());
            if !self.tree.contains_key(&p) {
                let id = self.tree_id;
                let root = self.catalog.skills[self.selected.unwrap()].path.clone();
                self.task(ui).spawn(move || {
                    let rows = reader::children(&root, &p).map_err(|e| e.to_string());
                    Update::Tree(id, p, rows)
                });
            }
        }
        self.rebuild()
    }
    fn select(&mut self, ui: &Ui, i: usize, toggle: bool) {
        let p = self.catalog.skills[i].path.clone();
        if self.selected == Some(i) && toggle && !p.is_file() {
            self.expand(ui, p.clone());
            if self.file != p.join("SKILL.md") {
                self.load(ui, p.join("SKILL.md"))
            }
            return;
        }
        self.clear();
        self.selected = Some(i);
        if p.is_file() {
            self.load(ui, p)
        } else {
            self.expand(ui, p.clone());
            self.load(ui, p.join("SKILL.md"));
        }
    }
    fn filter(&mut self, ui: &Ui) {
        self.batch.marked.clear();
        self.batch.anchor = None;
        self.rebuild();
        if self
            .selected
            .is_none_or(|i| !self.rows.iter().any(|r| matches!(r,Row::Skill(j) if i==*j)))
        {
            self.clear();
            if let Some(Row::Skill(i)) = self.rows.first() {
                self.select(ui, *i, false)
            }
        }
    }
    fn switch(&mut self, ui: &Ui, s: Scope) {
        self.filters = Default::default();
        self.scope = s;
        self.clear();
        self.status.clear();
        self.filter(ui)
    }
    fn branches(&mut self, root: &Path, depth: usize) {
        if !self.expanded.contains(root) {
            return;
        }
        if let Some(files) = self.tree.get(root).cloned() {
            for file in files {
                let p = file.path.clone();
                self.rows.push(Row::File(file, depth));
                self.branches(&p, depth + 1)
            }
        }
    }
    fn rebuild(&mut self) {
        self.rows.clear();
        self.states = if self.filters.effective {
            self.filters.classify(&self.catalog, &self.scope)
        } else {
            HashMap::new()
        };
        let query = self.query.trim().to_lowercase();
        for i in 0..self.catalog.skills.len() {
            let s = &self.catalog.skills[i];
            let duplicate = |other: &catalog::Skill| other.title == s.title;
            let dup = self.catalog.skills.get(i + 1).is_some_and(duplicate)
                || i.checked_sub(1)
                    .and_then(|j| self.catalog.skills.get(j))
                    .is_some_and(duplicate);
            if !self.filters.matches(i, s, &self.scope, &self.states, dup)
                || !s.search.contains(query.trim_start_matches('/'))
            {
                continue;
            }
            self.rows.push(Row::Skill(i));
            if Some(i) == self.selected {
                let p = s.path.clone();
                self.branches(&p, 1)
            }
        }
    }
    fn recount(&mut self) {
        self.counts.clear();
        self.locations = self.catalog.location_map();
        self.project_names.clear();
        let mut names = HashSet::new();
        for p in &self.catalog.projects {
            let title = name(p);
            if !names.insert(title.clone()) {
                self.project_names.insert(title);
            }
        }
        for s in &self.catalog.skills {
            let mut scopes = HashSet::from([Scope::All]);
            if s.linked() {
                scopes.insert(Scope::Links);
            }
            for e in &s.entries {
                if let Some(p) = &e.project {
                    scopes.insert(Scope::Project(p.clone()));
                } else if e.agent < catalog::MANAGED {
                    scopes.insert(Scope::Global);
                }
            }
            for i in &self.catalog.agents {
                let a = Scope::Agent(*i);
                if s.matches(&a) {
                    scopes.insert(a);
                }
            }
            for scope in scopes {
                *self.counts.entry(scope).or_default() += 1
            }
        }
        self.counts.insert(Scope::Issues, self.catalog.issues.len());
    }
    fn poll(&mut self, ui: &mut Ui) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Update::Conflict(id, index, version, diff)
                    if id == self.batch.generation && self.conflict.row == Some(index) =>
                {
                    self.conflict.diff = diff;
                    self.conflict.previous = version
                }
                Update::Removal(id, c) if id == self.batch.generation => self.removal = Some(c),
                Update::Diff(id, text) if id == self.diff.generation => self.diff.output = text,
                Update::Watch(id, path, stamp) if id == self.scan_id => {
                    self.watch.busy = false;
                    if path == self.file
                        && self.watch.stamp.replace(stamp).is_some_and(|s| s != stamp)
                    {
                        self.quick(ui, None)
                    }
                }
                Update::Sample(p, msg) if p == self.extra.path => self.sample = msg,
                Update::Progress(id, msg, data) if id == self.scan_id => {
                    self.discovery.progress = msg;
                    if let Some(data) = data {
                        self.catalog.merge(data);
                        self.recount();
                        self.rebuild();
                    }
                }
                Update::Scan(id, mut data) if id == self.scan_id => {
                    self.scanning = false;
                    let cancelled = self.stop.load(Ordering::Relaxed);
                    self.discovery.incomplete = cancelled || self.roots.incomplete;
                    if cancelled {
                        self.catalog.merge(data);
                        self.recount();
                        self.rebuild();
                        self.roots.incomplete = true;
                        self.roots.remember(&self.catalog);
                        if !cfg!(test) {
                            let _ = self.roots.save();
                            let _ = refresh::save(&self.roots, &self.catalog);
                        }
                        self.status = "扫描未完成 · 已保留新发现和原清单".into();
                        continue;
                    }
                    if self.discovery.incomplete {
                        self.status = "扫描未完成，请点击左上角刷新重新发现".into()
                    } else if self.status.is_empty() || !self.roots.parents.is_empty() {
                        let old = data
                            .projects
                            .iter()
                            .filter(|p| self.discovery.before.contains(*p))
                            .count();
                        self.status = format!(
                            "新增 {} · 已有 {old} · 候选 {} · 跳过 {} · 异常 {}",
                            data.projects.len() - old,
                            data.candidates.len(),
                            data.skipped,
                            data.issues.len()
                        );
                    }
                    data.retain_offline(&self.catalog, &self.roots);
                    let known = self.roots.known.clone();
                    self.roots.remember(&data);
                    if !cfg!(test)
                        && (known != self.roots.known
                            || Roots::load().incomplete != self.roots.incomplete)
                        && let Err(e) = self.roots.save()
                    {
                        self.status = e.to_string()
                    }
                    self.watch.checked = refresh::now();
                    if let Err(e) = refresh::save(&self.roots, &data) {
                        self.status = format!("无法保存缓存 · {e}")
                    }
                    let old = self.selected.map(|i| self.catalog.skills[i].path.clone());
                    let file = self.file.clone();
                    let open = self.expanded.clone();
                    let raw = self.raw;
                    self.clear();
                    self.batch.anchor = None;

                    self.catalog = data;
                    self.recount();
                    if let Scope::Project(p) = &self.scope
                        && !self.catalog.projects.contains(p)
                    {
                        self.scope = Scope::All
                    }
                    self.rebuild();
                    let paths = self
                        .rows
                        .iter()
                        .filter_map(|r| {
                            if let Row::Skill(i) = r {
                                Some(&self.catalog.skills[*i].path)
                            } else {
                                None
                            }
                        })
                        .collect::<HashSet<_>>();
                    self.batch.marked.retain(|p| paths.contains(p));
                    if let Some(i) = self.rows.iter().find_map(|r| match r {
                        Row::Skill(i) if old.as_ref() == Some(&self.catalog.skills[*i].path) => {
                            Some(*i)
                        }
                        _ => None,
                    }) {
                        self.select(ui, i, false);
                        for p in open {
                            if !self.expanded.contains(&p) {
                                self.expand(ui, p)
                            }
                        }
                        if file != self.file {
                            self.load(ui, file)
                        }
                        self.raw = raw
                    } else {
                        self.filter(ui)
                    }
                }
                Update::Tree(id, p, rows) if id == self.tree_id => match rows {
                    Ok(rows) => {
                        self.tree.insert(p, rows);
                        self.rebuild()
                    }
                    Err(e) => {
                        self.status = e;
                        self.expanded.remove(&p);
                    }
                },
                Update::File(id, result) if id == self.file_id => {
                    self.loading = false;
                    match result {
                        Ok(doc) => self.doc = Some(doc),
                        Err(e) => self.error = e,
                    }
                }
                Update::Preview(id, items) if id == self.batch.generation => {
                    self.batch.preview = Some(items)
                }
                Update::HistoryDiff(text) => {
                    self.history.message = text;
                    ui.open_dialog("undo-result")
                }
                Update::History(rows) => {
                    let alert = rows.iter().any(history::unresolved)
                        && !self.history.rows.iter().any(history::unresolved);
                    self.history.rows = rows;
                    if alert {
                        ui.open_dialog("history")
                    }
                }
                Update::Undone(msg) => {
                    self.copying = false;
                    self.history.message = msg;
                    self.history_load(ui);
                    self.quick(ui, None);
                    ui.open_dialog("undo-result")
                }
                Update::Finished(results) => {
                    self.history_load(ui);
                    self.copying = false;
                    let successes = results.iter().filter(|r| r.state == "成功").count();
                    self.status = format!(
                        "成功 {} · 跳过、取消或失败 {}",
                        successes,
                        results.len() - successes
                    );
                    self.batch.results = results;
                    self.batch.marked.clear();
                    self.quick(ui, None);
                    ui.open_dialog("results")
                }
                _ => (),
            }
        }
    }
}
fn palette() -> Theme {
    let mut t = Theme::dark().with_font_size(13);
    t.background = Color::hex(0x1c1e23);
    t.surface = Color::hex(0x24272d);
    t.muted = Color::hex(0x252930);
    t.foreground = Color::hex(0xe4e7ee);
    t.muted_foreground = Color::hex(0x959fad);
    t.border = Color::hex(0x333740);
    t.accent = Color::hex(0x8cbaff);
    t.ring = t.accent;
    t.accent_foreground = Color::hex(0x132440);
    t.accent_hover = Color::hex(0xa0c6ff);
    t
}
impl App for Client {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.started {
            self.started = true;
            self.history_load(ui);
            self.boot(ui)
        }
        self.poll(ui);
        self.monitor(ui);
        self.draw(ui)
    }
}
fn main() -> Result<(), cpui::Error> {
    let opts = Options::new("My Skills")
        .app_id("com.wcy.my-skills")
        .size(1240, 806)
        .min_size(930, 580)
        .centered()
        .appearance(Appearance::Dark)
        .theme(palette());
    cpui::run(opts, Client::new(Roots::load()))
}
#[cfg(test)]
mod tests;
