use super::*;
use catalog::{AGENTS, SHARED};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant, SystemTime},
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Default)]
pub struct Watch {
    pub stamp: Option<u64>,
    pub busy: bool,
    pub checked: u64,
    pub last: Option<Instant>,
}
fn cache() -> PathBuf {
    home().join(".my-skills/index.json")
}
pub fn forget_cache() {
    let _ = fs::remove_file(cache());
}
pub fn save(roots: &Roots, data: &Catalog) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let file = cache();
    fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec(&(now(), roots, data))?)?;
    fs::rename(tmp, file)
}
fn restore(roots: &Roots) -> Option<(u64, Catalog)> {
    if cfg!(test) {
        return None;
    }
    let (time, scope, data): (u64, Roots, Catalog) =
        serde_json::from_slice(&fs::read(cache()).ok()?).ok()?;
    if serde_json::to_vec(&scope).ok() != serde_json::to_vec(roots).ok()
        || data.agents.iter().any(|i| *i >= AGENTS.len())
        || data
            .skills
            .iter()
            .any(|s| s.entries.is_empty() || s.entries.iter().any(|e| e.agent >= AGENTS.len()))
    {
        return None;
    }
    Some((time, data))
}
pub fn paths(home: &Path, r: &Roots, c: &Catalog) -> Vec<PathBuf> {
    let mut paths: Vec<_> = AGENTS[..=SHARED]
        .iter()
        .map(|a| home.join(a.global))
        .collect();
    paths.extend(r.sources.iter().map(|s| s.path.clone()));
    for (p, dirs) in c.location_map() {
        paths.push(p);
        for dir in dirs {
            for a in &AGENTS[..=SHARED] {
                if !a.local.is_empty() {
                    paths.push(dir.join(a.local))
                }
            }
            for s in &r.sources {
                if sources::relative_ok(&s.relative) {
                    paths.push(dir.join(&s.relative))
                }
            }
        }
    }
    for s in &c.skills {
        paths.push(s.path.clone());
        paths.push(s.path.join("SKILL.md"));
        paths.extend(s.entries.iter().map(|e| e.path.clone()));
    }
    paths.retain(|p| !r.blocks(p));
    paths.sort();
    paths.dedup();
    paths
}
pub fn fingerprint(paths: &[PathBuf]) -> u64 {
    let mut hash = DefaultHasher::new();
    for p in paths {
        p.hash(&mut hash);
        if let Ok(m) = p.symlink_metadata() {
            m.len().hash(&mut hash);
            m.modified().ok().hash(&mut hash);
            if m.is_symlink() {
                fs::read_link(p).ok().hash(&mut hash)
            }
        }
    }
    hash.finish()
}
impl Client {
    pub fn boot(&mut self, ui: &Ui) {
        if let Some((time, data)) = restore(&self.roots) {
            self.watch.checked = time;
            self.catalog = data;
            self.recount();
            self.rebuild();
            self.status = format!("缓存 · {} 秒前，正在复查", now().saturating_sub(time));
        } else if !self.roots.projects.is_empty() && !self.roots.incomplete {
            // Migrate explicit pre-index projects without repeating an authorized volume walk.
            let mut initial = self.roots.clone();
            initial.parents.clear();
            initial.projects.extend(initial.known.clone());
            initial.projects.sort();
            initial.projects.dedup();
            self.scan_roots(ui, initial);
            return;
        }
        self.quick(ui, None)
    }
    pub fn monitor(&mut self, ui: &mut Ui) {
        if ["copy", "conflict", "remove", "undo", "compare", "relink"]
            .iter()
            .any(|k| ui.is_dialog_open(k))
        {
            ui.request_repaint_after(Duration::from_secs(5));
            return;
        }
        if self.scanning || self.copying || self.discovery.incomplete || self.watch.busy {
            return;
        }
        let delay = Duration::from_secs(5);
        let elapsed = self.watch.last.get_or_insert_with(Instant::now).elapsed();
        if self.watch.stamp.is_some() && elapsed < delay {
            ui.request_repaint_after(delay - elapsed);
            return;
        }
        self.watch.last = Some(Instant::now());
        self.watch.busy = true;
        let id = self.scan_id;
        let mut files = paths(&home(), &self.roots, &self.catalog);
        if !self.file.as_os_str().is_empty() {
            files.push(self.file.clone())
        }
        let path = self.file.clone();
        self.task(ui)
            .spawn(move || Update::Watch(id, path, fingerprint(&files)));
    }
    pub fn quick(&mut self, ui: &Ui, only: Option<PathBuf>) {
        let mut roots = self.roots.clone();
        roots.shallow = true;
        roots.candidates = self.catalog.candidates.clone();
        roots.locations = self.catalog.location_map();
        roots.focus = only;
        self.scan_roots(ui, roots)
    }
}
