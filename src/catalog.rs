use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub fn home() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| std::env::home_dir().unwrap_or_default())
        .clone()
}
pub fn brief(p: &Path) -> String {
    let h = home();
    p.strip_prefix(&h)
        .map(|x| format!("~/{}", x.display()))
        .unwrap_or_else(|_| p.display().to_string())
}
pub fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub struct Agent {
    pub name: &'static str,
    pub global: &'static str,
    pub local: &'static str,
    pub shared: bool,
}
pub const AGENTS: &[Agent] = &[
    Agent {
        name: "Codex",
        global: ".codex/skills",
        local: ".codex/skills",
        shared: true,
    },
    Agent {
        name: "Claude Code",
        global: ".claude/skills",
        local: ".claude/skills",
        shared: false,
    },
    Agent {
        name: "OpenCode",
        global: ".config/opencode/skills",
        local: ".opencode/skills",
        shared: true,
    },
    Agent {
        name: "Pi",
        global: ".pi/agent/skills",
        local: ".pi/skills",
        shared: true,
    },
    Agent {
        name: "Gemini CLI",
        global: ".gemini/skills",
        local: ".gemini/skills",
        shared: true,
    },
    Agent {
        name: "CodeBuddy",
        global: ".codebuddy/skills",
        local: ".codebuddy/skills",
        shared: true,
    },
    Agent {
        name: "DeepSeek Harness",
        global: ".dsh/skills",
        local: ".dsh/skills",
        shared: true,
    },
    Agent {
        name: "WorkBuddy",
        global: ".workbuddy/skills",
        local: ".workbuddy/skills",
        shared: false,
    },
    Agent {
        name: "OpenClaw",
        global: ".openclaw/skills",
        local: "",
        shared: true,
    },
    Agent {
        name: "Cursor",
        global: ".cursor/skills",
        local: ".cursor/skills",
        shared: false,
    },
    Agent {
        name: "Copilot",
        global: ".copilot/skills",
        local: ".github/skills",
        shared: false,
    },
    Agent {
        name: "共享目录",
        global: ".agents/skills",
        local: ".agents/skills",
        shared: false,
    },
    Agent {
        name: "系统与插件",
        global: "",
        local: "",
        shared: false,
    },
    Agent {
        name: "自定义来源",
        global: "",
        local: "",
        shared: false,
    },
];
pub const SHARED: usize = 11;
pub const MANAGED: usize = 12;
pub const CUSTOM: usize = 13;
pub fn destination(i: usize, project: Option<&Path>) -> PathBuf {
    let a = &AGENTS[i];
    match project {
        Some(p) => p.join(if i == 0 {
            AGENTS[SHARED].local
        } else {
            a.local
        }),
        None if i == 0 => home().join(AGENTS[SHARED].global),
        None => home().join(a.global),
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Roots {
    #[serde(skip)]
    pub shallow: bool,
    #[serde(skip)]
    pub focus: Option<PathBuf>,
    #[serde(skip)]
    pub locations: HashMap<PathBuf, Vec<PathBuf>>,
    #[serde(skip)]
    pub candidates: Vec<PathBuf>,
    pub incomplete: bool,
    pub known: Vec<PathBuf>,
    pub associated: std::collections::BTreeMap<PathBuf, Option<PathBuf>>,
    pub excluded: Vec<PathBuf>,
    pub sources: Vec<crate::sources::Source>,
    pub projects: Vec<PathBuf>,
    pub parents: Vec<PathBuf>,
    pub ignored: Vec<PathBuf>,
}
impl Roots {
    pub fn intersects(&self, p: &Path) -> bool {
        self.excluded
            .iter()
            .any(|x| p.starts_with(x) || x.starts_with(p))
    }
    pub fn blocks(&self, p: &Path) -> bool {
        self.excluded.iter().any(|x| p.starts_with(x))
    }
    fn config() -> PathBuf {
        home().join(".my-skills/roots.json")
    }
    pub fn load() -> Self {
        fs::read(Self::config())
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let file = Self::config();
        fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    All,
    Global,
    Agent(usize),
    Project(PathBuf),
    Links,
    Issues,
}
impl Scope {
    pub fn label(&self) -> String {
        match self {
            Self::All => "全部技能".into(),
            Self::Global => "全局".into(),
            Self::Links => "链接引用".into(),
            Self::Issues => "异常".into(),
            Self::Project(p) => name(p),
            Self::Agent(a) => AGENTS[*a].name.into(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub agent: usize,
    pub path: PathBuf,
    pub project: Option<PathBuf>,
    pub linked: bool,
}
impl Entry {
    pub fn matches(&self, s: &Scope) -> bool {
        match s {
            Scope::Agent(i) => {
                self.project.is_none()
                    && (self.agent == *i
                        || (self.agent == SHARED && AGENTS[*i].shared)
                        || (*i == 2 && self.agent == 1))
            }
            Scope::Project(p) => self.project.as_ref() == Some(p),
            Scope::Global => self.project.is_none() && self.agent < MANAGED,
            Scope::Links => self.linked,
            _ => true,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Skill {
    pub path: PathBuf,
    pub title: String,
    pub description: String,
    pub entries: Vec<Entry>,
    pub search: String,
}
impl Skill {
    pub fn matches(&self, scope: &Scope) -> bool {
        *scope != Scope::Issues && self.entries.iter().any(|e| e.matches(scope))
    }
    pub fn linked(&self) -> bool {
        self.entries.iter().any(|e| e.linked)
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default)]
    pub pending: std::collections::BTreeMap<PathBuf, usize>,
    #[serde(default)]
    pub boundaries: HashSet<PathBuf>,
    #[serde(default)]
    pub broken: Vec<Entry>,
    pub offline: HashSet<PathBuf>,
    pub candidates: Vec<PathBuf>,
    pub skipped: usize,
    pub skills: Vec<Skill>,
    pub agents: Vec<usize>,
    pub detected: Vec<usize>,
    pub projects: Vec<PathBuf>,
    pub issues: Vec<String>,
}
struct Scan<'a> {
    deferred: Vec<(PathBuf, usize, Option<PathBuf>)>,
    paused: &'a AtomicBool,
    progress: &'a mut dyn FnMut(String, Option<Catalog>),
    last: std::time::Instant,
    published: (usize, usize),
    data: Catalog,
    index: HashMap<PathBuf, usize>,
    seen: HashSet<PathBuf>,
    project_set: HashSet<PathBuf>,
    global: Vec<PathBuf>,
    roots: &'a Roots,
    stop: &'a AtomicBool,
}
pub fn header(s: &str) -> (String, String) {
    let mut key = "";
    let mut title = String::new();
    let mut desc = String::new();
    let mut lines = s.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (title, desc);
    }
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if line.starts_with(' ') && key == "description" {
            desc.push(' ');
            desc.push_str(line.trim());
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        key = k;
        let v = v.trim().trim_matches(['\'', '"']);
        if k == "name" {
            title = v.into()
        } else if k == "description" && !["|", ">", ">-", "|-"].contains(&v) {
            desc = v.into()
        }
    }
    (title, desc.trim().into())
}
impl Scan<'_> {
    fn error(&mut self, p: &Path, e: impl std::fmt::Display) {
        self.data.issues.push(format!("{}  ·  {e}", brief(p)))
    }
    fn add(&mut self, p: &Path, a: usize, project: Option<&Path>) {
        let real = match p.canonicalize() {
            Ok(x) => x,
            Err(e) => return self.error(p, e),
        };
        if self.roots.intersects(&real) || self.roots.intersects(p) {
            return;
        }
        let entry = Entry {
            agent: a,
            path: p.to_owned(),
            project: project.map(Path::to_owned),
            linked: real != p,
        };
        if let Some(i) = self.index.get(&real) {
            let s = &mut self.data.skills[*i];
            s.search.push_str(&format!(" {}", brief(p).to_lowercase()));
            if !s.entries.iter().any(|e| e.path == entry.path) {
                s.entries.push(entry);
            }
            return;
        }
        let file = if real.is_file() {
            real.clone()
        } else {
            real.join("SKILL.md")
        };
        if !file.is_file() || file.is_symlink() {
            return self.error(p, "缺少常规 SKILL.md");
        }
        let mut bytes = Vec::new();
        if let Err(e) =
            fs::File::open(&file).and_then(|f| BufReader::new(f).take(8192).read_to_end(&mut bytes))
        {
            return self.error(&file, e);
        }
        let (title, description) = header(&String::from_utf8_lossy(&bytes));
        if !real.is_file() && (title.is_empty() || description.is_empty()) {
            self.error(p, "缺少技能名称或描述，请检查文件头");
            if project.is_some() {
                return;
            }
        }
        let title = if title.is_empty() { name(p) } else { title };
        let search =
            format!("{} {} {} {}", title, description, brief(p), brief(&real)).to_lowercase();
        self.index.insert(real.clone(), self.data.skills.len());
        self.data.skills.push(Skill {
            path: real,
            title,
            description,
            entries: vec![entry],
            search,
        });
    }
    fn source(&mut self, root: &Path, a: usize, project: Option<&Path>) -> bool {
        let before = self.data.skills.len();
        let boundary = project.map(|p| p.canonicalize().unwrap_or_else(|_| p.to_owned()));
        let mut stack = vec![root.to_owned()];
        let mut paths = HashSet::new();
        let mut found = false;
        let mut entries = 0;
        while let Some(dir) = stack.pop() {
            if self.roots.blocks(&dir) {
                continue;
            }
            if self.cancelled() {
                break;
            }
            if dir.canonicalize().is_ok_and(|p| self.roots.blocks(&p)) {
                continue;
            }
            if boundary.is_none()
                && dir
                    .canonicalize()
                    .is_ok_and(|real| !self.global.iter().any(|p| real.starts_with(p)))
            {
                self.error(&dir, "链接指向未授权目录，请添加自定义来源");
                continue;
            }
            if let Some(project) = boundary.as_ref()
                && let Ok(real) = dir.canonicalize()
                && !real.starts_with(project)
            {
                self.error(&dir, "技能目录指向项目外，已跳过");
                continue;
            }
            if !paths.insert(dir.canonicalize().unwrap_or_else(|_| dir.clone())) {
                continue;
            }
            let items = match fs::read_dir(&dir) {
                Ok(r) => r,
                Err(e) => {
                    self.error(&dir, e);
                    continue;
                }
            };
            for next in items {
                let x = match next {
                    Ok(x) => x,
                    Err(err) => {
                        self.error(&dir, err);
                        continue;
                    }
                };
                entries += 1;
                if self.cancelled() {
                    break;
                }
                let p = x.path();
                if self.roots.blocks(&p) {
                    continue;
                }
                if x.file_name().to_string_lossy().starts_with('.')
                    || x.file_name() == "node_modules"
                {
                    continue;
                }
                if p.is_symlink() && !p.is_dir() {
                    if let Err(e) = p.canonicalize() {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            self.data.broken.push(Entry {
                                path: p.clone(),
                                agent: a,
                                project: project.map(Path::to_owned),
                                linked: true,
                            });
                            self.error(&p, "链接目标不存在")
                        } else {
                            self.error(&p, e)
                        }
                    }
                    continue;
                }
                if p.is_file()
                    && matches!(a, 2 | 3 | 6)
                    && dir == root
                    && p.extension().is_some_and(|e| e == "md")
                {
                    if !p.is_symlink() {
                        self.add(&p, a, project);
                        found = true;
                    }
                    continue;
                }
                if !p.is_dir() {
                    continue;
                }
                if boundary.is_none()
                    && p.is_symlink()
                    && p.canonicalize().is_ok_and(|real| {
                        !self.global.iter().any(|d| real.starts_with(d))
                            && !self.index.contains_key(&real)
                    })
                {
                    self.deferred.push((p, a, None));
                    continue;
                }
                if let Some(project) = boundary.as_ref()
                    && p.is_symlink()
                    && p.canonicalize()
                        .is_ok_and(|t| !t.starts_with(project) && !self.index.contains_key(&t))
                {
                    self.deferred
                        .push((p, a, project.as_path().to_owned().into()));
                    continue;
                }
                if p.join("SKILL.md").is_file() {
                    self.add(&p, a, project);
                    found |= self
                        .index
                        .contains_key(&p.canonicalize().unwrap_or_default());
                } else if !p.is_symlink() && matches!(a, 2 | 3 | SHARED) {
                    stack.push(p)
                } else if a != CUSTOM {
                    self.error(&p, "未找到 SKILL.md")
                }
            }
        }
        if entries == 0 && project.is_some() && !self.cancelled() && !self.roots.blocks(root) {
            self.error(root, "技能入口为空")
        }
        found || self.data.skills.len() > before
    }
    fn cancelled(&self) -> bool {
        while self.paused.load(Ordering::Relaxed) && !self.stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(35))
        }
        self.stop.load(Ordering::Relaxed)
    }
    fn tick(&mut self, dir: &Path) {
        if self.last.elapsed().as_millis() < 220 {
            return;
        }
        self.last = std::time::Instant::now();
        let n = (self.data.skills.len(), self.data.projects.len());
        let snapshot = (n != self.published).then(|| self.data.clone());
        self.published = n;
        (self.progress)(
            format!(
                "扫描 {} · 跳过 {} · 异常 {}",
                brief(dir),
                self.data.skipped,
                self.data.issues.len()
            ),
            snapshot,
        );
    }
    fn walk(&mut self, root: &Path, home: &Path, explicit: bool) {
        if self.roots.blocks(root) {
            return;
        }
        if root.is_symlink()
            || (home == self::home() && root.canonicalize().is_ok_and(|p| p != root))
        {
            self.error(root, "扫描根已变为链接，请重新授权");
            return;
        }
        let mut stack = vec![(root.to_owned(), explicit.then(|| root.to_owned()))];
        while let Some((dir, mut repo)) = stack.pop() {
            if self.cancelled() {
                return;
            }
            if self.roots.blocks(&dir)
                || self.roots.ignored.contains(&dir)
                || ((self.roots.parents.contains(&dir) || self.roots.projects.contains(&dir))
                    && !self.seen.insert(dir.clone()))
            {
                continue;
            }
            self.tick(&dir);
            let list = match fs::read_dir(&dir) {
                Ok(l) => l,
                Err(e) => {
                    self.error(&dir, e);
                    continue;
                }
            };
            let mut children = Vec::new();
            let mut inputs = vec![];
            let mut package = false;
            if self.roots.projects.contains(&dir) {
                repo = Some(dir.clone())
            }
            for entry in list {
                if self.cancelled() {
                    return;
                }
                let item = match entry {
                    Ok(i) => i,
                    Err(e) => {
                        self.error(&dir, e);
                        continue;
                    }
                };
                self.tick(&dir);
                let filename = item.file_name();
                let n = filename.to_string_lossy();
                if n == ".git" {
                    self.data.boundaries.insert(dir.clone());
                    repo = Some(dir.clone());
                    continue;
                }
                if n == "SKILL.md" && item.file_type().is_ok_and(|t| t.is_file()) {
                    package = true;
                    continue;
                }
                if n.starts_with('.') || !self.roots.sources.is_empty() {
                    if dir != home {
                        for (i, a) in AGENTS[..=SHARED].iter().enumerate() {
                            if a.local.split('/').next() == Some(n.as_ref()) {
                                inputs.push((i, dir.join(a.local)))
                            }
                        }
                        for custom in &self.roots.sources {
                            if custom.relative.split('/').next() == Some(n.as_ref())
                                && crate::sources::relative_ok(&custom.relative)
                            {
                                inputs.push((CUSTOM, dir.join(&custom.relative)))
                            }
                        }
                    }
                    if n.starts_with('.') && !matches!(&*n, ".worktrees" | ".worktree") {
                        self.data.skipped += 1;
                        continue;
                    }
                }
                let ty = match item.file_type() {
                    Ok(t) => t,
                    Err(e) => {
                        self.error(&item.path(), e);
                        continue;
                    }
                };
                if !ty.is_dir() {
                    self.data.skipped += usize::from(ty.is_symlink());
                    continue;
                }
                if matches!(
                    &*n,
                    "node_modules"
                        | "target"
                        | "vendor"
                        | "dist"
                        | "build"
                        | "__pycache__"
                        | "venv"
                        | "DerivedData"
                        | "Pods"
                        | "Library"
                        | "Applications"
                        | "System"
                        | "proc"
                        | "sys"
                        | "Volumes"
                        | "private"
                ) || n.ends_with(".app")
                    || (dir.parent().is_none()
                        && matches!(
                            &*n,
                            "dev"
                                | "usr"
                                | "bin"
                                | "sbin"
                                | "run"
                                | "var"
                                | "boot"
                                | "etc"
                                | "opt"
                                | "net"
                                | "Network"
                                | "mnt"
                                | "media"
                        ))
                {
                    self.data.skipped += 1;
                    continue;
                }
                children.push(item.path());
            }
            if package {
                if !self.index.contains_key(&dir)
                    && !self.roots.sources.iter().any(|s| dir.starts_with(&s.path))
                {
                    self.data.candidates.push(dir)
                }
                continue;
            }
            let owner = repo.as_deref().unwrap_or(&dir);
            for (i, src) in inputs {
                if self.roots.blocks(&src) {
                    continue;
                }
                match src.try_exists() {
                    Ok(false) if !src.is_symlink() => continue,
                    Err(e) => {
                        self.error(&src, e);
                        continue;
                    }
                    _ => (),
                }
                if self.source(&src, i, Some(owner)) && self.project_set.insert(owner.into()) {
                    self.data.projects.push(owner.into())
                }
            }
            stack.extend(children.into_iter().map(|p| (p, repo.clone())));
        }
    }
}
#[cfg(test)]
pub fn scan(home: &Path, roots: &Roots, stop: &AtomicBool) -> Catalog {
    discover(home, roots, stop, &AtomicBool::default(), &mut |_, _| {})
}
pub fn discover(
    home: &Path,
    roots: &Roots,
    stop: &AtomicBool,
    paused: &AtomicBool,
    progress: &mut dyn FnMut(String, Option<Catalog>),
) -> Catalog {
    let base = home.canonicalize().unwrap_or_else(|_| home.into());
    let mut global: Vec<_> = AGENTS[..=SHARED]
        .iter()
        .map(|a| base.join(a.global))
        .collect();
    global.extend(roots.sources.iter().map(|s| s.path.clone()));
    global.extend(
        [
            ".codex/plugins/cache",
            ".claude/plugins/cache",
            ".openclaw/workspace/skills",
            ".workbuddy-ai/skills",
        ]
        .map(|p| base.join(p)),
    );
    global.push(PathBuf::from("/etc/codex/skills"));
    #[cfg(target_os = "macos")]
    global.push(PathBuf::from("/private/etc/codex/skills"));
    let mut s = Scan {
        deferred: vec![],
        paused,
        progress,
        last: std::time::Instant::now(),
        published: (0, 0),
        global,
        data: Catalog::default(),
        index: HashMap::new(),
        roots,
        stop,
        seen: HashSet::new(),
        project_set: HashSet::new(),
    };
    for (i, a) in AGENTS.iter().enumerate() {
        if i > SHARED {
            continue;
        }
        let path = home.join(a.global);
        let binaries = [
            "codex",
            "claude",
            "opencode",
            "pi",
            "gemini",
            "codebuddy",
            "dsh",
            "workbuddy",
            "openclaw",
            "cursor",
            "copilot",
        ];
        if let Some(bin) = binaries.get(i)
            && home == self::home()
            && std::env::var_os("PATH")
                .is_some_and(|v| std::env::split_paths(&v).any(|p| p.join(bin).is_file()))
        {
            s.data.detected.push(i);
        }
        if s.data.detected.contains(&i)
            || path.parent().is_some_and(Path::is_dir)
            || (a.global.starts_with(".pi/") && home.join(".pi").is_dir())
            || i == SHARED
        {
            s.data.agents.push(i)
        }
        if roots.blocks(&path) {
            continue;
        }
        if let Err(err) = path.try_exists() {
            s.error(&path, err);
        } else if path.is_dir() || path.is_symlink() {
            s.source(&path, i, None);
        }
    }
    for src in &roots.sources {
        s.source(&src.path, CUSTOM, None);
    }
    for root in [
        home.join(".codex/skills/.system"),
        home.join(".openclaw/workspace/skills"),
        home.join(".workbuddy-ai/skills"),
        PathBuf::from("/etc/codex/skills"),
    ] {
        if !roots.blocks(&root) && root.is_dir() {
            s.source(&root, MANAGED, None);
        }
    }
    for cache in [".codex/plugins/cache", ".claude/plugins/cache"] {
        let root = home.join(cache);
        if root.canonicalize().is_ok_and(|p| !s.global.contains(&p)) {
            s.error(&root, "缓存指向未授权目录");
            continue;
        }
        let mut todo = vec![(root, 0)];
        while let Some((path, d)) = todo.pop() {
            if roots.blocks(&path) {
                continue;
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if d > 0 && name(&path) == "skills" {
                s.source(&path, MANAGED, None);
                continue;
            }
            if d < 4
                && let Ok(list) = fs::read_dir(path)
            {
                for child in list.flatten() {
                    if child.file_type().is_ok_and(|t| t.is_dir()) {
                        todo.push((child.path(), d + 1))
                    }
                }
            }
        }
    }
    for i in [MANAGED, CUSTOM] {
        if s.data
            .skills
            .iter()
            .any(|x| x.entries.iter().any(|e| e.agent == i))
        {
            s.data.agents.push(i)
        }
    }
    if roots.shallow {
        s.data.candidates = roots.candidates.clone();
        let mut checked = HashSet::new();
        for p in roots.known.iter().chain(&roots.projects) {
            if s.cancelled() {
                break;
            }
            if !roots.permits(p) || !checked.insert(p) || crate::projects::offline(p) {
                continue;
            }
            if roots.focus.as_ref().is_some_and(|q| p.starts_with(q)) {
                s.walk(p, home, true);
                continue;
            }
            let dirs = roots
                .locations
                .get(p)
                .cloned()
                .unwrap_or_else(|| vec![p.clone()]);
            for dir in dirs {
                if !roots.permits(&dir) || !dir.canonicalize().is_ok_and(|x| x == dir) {
                    continue;
                }
                for (i, a) in AGENTS[..=SHARED].iter().enumerate() {
                    let path = dir.join(a.local);
                    if !a.local.is_empty()
                        && !roots.blocks(&path)
                        && (path.is_dir() || path.is_symlink())
                    {
                        s.source(&path, i, Some(p));
                    }
                }
                for x in &roots.sources {
                    if crate::sources::relative_ok(&x.relative)
                        && !roots.blocks(&dir.join(&x.relative))
                        && dir.join(&x.relative).is_dir()
                    {
                        s.source(&dir.join(&x.relative), CUSTOM, Some(p));
                    }
                }
            }
        }
        if let Some(path) = &roots.focus
            && !checked.contains(path)
        {
            s.walk(path, home, false)
        }
    } else {
        for p in &roots.projects {
            if roots.blocks(p) || roots.ignored.contains(p) {
                continue;
            }
            if s.project_set.insert(p.clone()) {
                s.data.projects.push(p.clone())
            }
            s.walk(p, home, true)
        }
        let mut parents = roots.parents.clone();
        parents.sort();
        for p in &parents {
            s.walk(p, home, false)
        }
    }
    for p in roots.known.iter().chain(&roots.projects) {
        if s.cancelled() {
            break;
        }
        if !roots.permits(p) {
            continue;
        }
        if p.join(".git").exists() {
            s.data.boundaries.insert(p.clone());
        }
        if crate::projects::offline(p) {
            s.data.offline.insert(p.clone());
            s.error(p, "离线、无权限或真实位置变化");
        }
        if s.project_set.insert(p.clone()) {
            s.data.projects.push(p.clone())
        }
    }
    for (p, project) in &roots.associated {
        if s.cancelled() {
            break;
        }
        if roots.permits(p)
            && project.as_ref().is_none_or(|a| s.data.projects.contains(a))
            && p.canonicalize().is_ok_and(|q| q == *p)
        {
            s.add(p, CUSTOM, project.as_deref());
            s.data.candidates.retain(|c| c != p);
            if !s.data.agents.contains(&CUSTOM) {
                s.data.agents.push(CUSTOM)
            }
        }
    }
    for (path, a, owner) in std::mem::take(&mut s.deferred) {
        if roots.blocks(&path) || path.canonicalize().is_ok_and(|p| roots.blocks(&p)) {
            continue;
        }
        if path.canonicalize().is_ok_and(|p| s.index.contains_key(&p)) {
            s.add(&path, a, owner.as_deref());
            if let Some(owner) = owner
                && s.project_set.insert(owner.clone())
            {
                s.data.projects.push(owner)
            }
        } else {
            if let Ok(real) = path.canonicalize()
                && let Some(dir) = real.parent()
                && !roots.blocks(dir)
                && dir != base
                && dir.parent().is_some()
                && !roots.sources.iter().any(|x| x.path == dir)
            {
                *s.data.pending.entry(dir.into()).or_default() += 1;
            }
            s.error(&path, "链接目标未授权或无法识别，请核对来源")
        }
    }
    s.data
        .skills
        .sort_by_cached_key(|s| (s.title.to_lowercase(), s.path.clone()));
    s.data.candidates.sort();
    s.data.candidates.dedup();
    s.data.projects.sort();
    s.data.issues.sort();
    s.data
}
impl Catalog {
    pub fn merge(&mut self, other: Self) {
        let mut index: HashMap<_, _> = self
            .skills
            .iter()
            .enumerate()
            .map(|(i, s)| (s.path.clone(), i))
            .collect();
        for s in other.skills {
            if let Some(i) = index.get(&s.path) {
                let old = &mut self.skills[*i];
                for e in s.entries {
                    if !old.entries.iter().any(|a| a.path == e.path) {
                        old.search
                            .push_str(&format!(" {}", brief(&e.path).to_lowercase()));
                        old.entries.push(e)
                    }
                }
            } else {
                index.insert(s.path.clone(), self.skills.len());
                self.skills.push(s)
            }
        }
        let mut projects: HashSet<_> = self.projects.iter().cloned().collect();
        for p in other.projects {
            if projects.insert(p.clone()) {
                self.projects.push(p)
            }
        }
        self.agents = other.agents;
        self.pending.extend(other.pending);
        self.boundaries.extend(other.boundaries);
        self.detected = other.detected;
        self.candidates = other.candidates;
        self.issues = other.issues;
        self.skipped = other.skipped;
    }
}
