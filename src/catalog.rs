use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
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
    pub sources: Vec<crate::sources::Source>,
    pub projects: Vec<PathBuf>,
    pub parents: Vec<PathBuf>,
    pub ignored: Vec<PathBuf>,
}
impl Roots {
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
#[derive(Clone, Debug)]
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
#[derive(Debug)]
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
#[derive(Default)]
pub struct Catalog {
    pub skills: Vec<Skill>,
    pub agents: Vec<usize>,
    pub detected: Vec<usize>,
    pub projects: Vec<PathBuf>,
    pub issues: Vec<String>,
}
struct Scan<'a> {
    data: Catalog,
    index: HashMap<PathBuf, usize>,
    seen: HashSet<PathBuf>,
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
        while let Some(dir) = stack.pop() {
            if self.stop.load(Ordering::Relaxed) {
                break;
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
            for x in items.flatten() {
                let p = x.path();
                if x.file_name().to_string_lossy().starts_with('.')
                    || x.file_name() == "node_modules"
                {
                    continue;
                }
                if p.is_symlink() && !p.is_dir() {
                    if !p.is_file() {
                        self.error(&p, "链接不可用")
                    }
                    continue;
                }
                if p.is_file()
                    && matches!(a, 2 | 3 | 6)
                    && dir == root
                    && p.extension().is_some_and(|e| e == "md")
                {
                    if !p.is_symlink() {
                        self.add(&p, a, project)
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
                    self.error(&p, "链接指向未授权目录，请添加自定义来源");
                    continue;
                }
                if let Some(project) = boundary.as_ref()
                    && p.is_symlink()
                    && p.canonicalize()
                        .is_ok_and(|t| !t.starts_with(project) && !self.index.contains_key(&t))
                {
                    self.error(&p, "链接指向未收录的项目外目录");
                    continue;
                }
                if p.join("SKILL.md").is_file() {
                    self.add(&p, a, project);
                    found |= self
                        .index
                        .contains_key(&p.canonicalize().unwrap_or_default());
                } else if !p.is_symlink() && matches!(a, 2 | 3 | SHARED) {
                    stack.push(p)
                }
            }
        }
        found || self.data.skills.len() > before
    }
    fn walk(&mut self, root: &Path, home: &Path, explicit: bool) {
        if !root.is_dir() {
            self.error(root, "目录不可访问");
            return;
        }
        let mut stack = vec![(root.to_owned(), explicit.then(|| root.to_owned()))];
        while let Some((dir, mut repo)) = stack.pop() {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            if self.roots.ignored.contains(&dir) || !self.seen.insert(dir.clone()) {
                continue;
            }
            if dir.join(".git").exists() || self.roots.projects.contains(&dir) {
                repo = Some(dir.clone())
            }
            let owner = repo.as_ref().unwrap_or(&dir);
            for custom in &self.roots.sources {
                if crate::sources::relative_ok(&custom.relative) {
                    let sub = dir.join(&custom.relative);
                    if sub.is_dir()
                        && self.source(&sub, CUSTOM, Some(owner))
                        && !self.data.projects.contains(owner)
                    {
                        self.data.projects.push(owner.clone());
                    }
                }
            }
            let list = match fs::read_dir(&dir) {
                Ok(l) => l,
                Err(e) => {
                    self.error(&dir, e);
                    continue;
                }
            };
            for item in list.flatten() {
                if self.stop.load(Ordering::Relaxed) {
                    return;
                }
                let filename = item.file_name();
                let n = filename.to_string_lossy();
                if n.starts_with('.') {
                    if dir != home {
                        for (i, a) in AGENTS.iter().enumerate() {
                            if a.local.split('/').next() == Some(n.as_ref()) {
                                let src = dir.join(a.local);
                                if (src.is_dir() || src.is_symlink())
                                    && self.source(&src, i, Some(owner))
                                    && !self.data.projects.contains(owner)
                                {
                                    self.data.projects.push(owner.clone())
                                }
                            }
                        }
                    }
                    continue;
                }
                if matches!(
                    n.as_ref(),
                    "node_modules"
                        | "target"
                        | "Library"
                        | "vendor"
                        | "dist"
                        | "build"
                        | "__pycache__"
                        | "Applications"
                        | "System"
                        | "proc"
                        | "sys"
                        | "Volumes"
                        | "private"
                ) {
                    continue;
                }
                if dir.parent().is_none() && n == "dev" {
                    continue;
                }
                if item.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push((item.path(), repo.clone()))
                }
            }
        }
    }
}
pub fn scan(home: &Path, roots: &Roots, stop: &AtomicBool) -> Catalog {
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
        global,
        data: Catalog::default(),
        index: HashMap::new(),
        roots,
        stop,
        seen: HashSet::new(),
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
        if root.is_dir() {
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
    for p in &roots.projects {
        if !s.data.projects.contains(p) {
            s.data.projects.push(p.clone())
        }
        s.walk(p, home, true)
    }
    for p in &roots.parents {
        s.walk(p, home, false)
    }
    s.data
        .skills
        .sort_by_cached_key(|s| (s.title.to_lowercase(), s.path.clone()));
    s.data.projects.sort();
    s.data.issues.sort();
    s.data
}
