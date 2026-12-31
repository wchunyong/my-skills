use super::*;
use catalog::{AGENTS, SHARED};
use package::revision;
use serde::{Deserialize, Serialize};
use std::{fs, io, time::SystemTime};
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub base: PathBuf,
    pub agent: usize,
    pub folder: PathBuf,
}
impl Target {
    pub fn new(project: Option<&Path>, agent: usize) -> Self {
        Self {
            base: project.map(Path::to_owned).unwrap_or_else(home),
            agent,
            folder: catalog::destination(agent, project),
        }
    }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Copy,
    Link,
    Convert,
    Move,
    Replace,
    Remove,
    Unlink,
}
impl Mode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Copy => "复制",
            Self::Link => "软链接",
            Self::Remove => "移除实际内容",
            Self::Unlink => "解除链接",
            Self::Replace => "替换",
            Self::Move => "移动",
            Self::Convert => "链接转副本",
        }
    }
}
#[derive(Clone, Default)]
pub struct CopyPlan {
    pub overrides: HashMap<usize, Mode>,
    pub retry: Option<HashSet<(PathBuf, PathBuf)>>,
    pub origins: HashMap<PathBuf, moving::Origin>,
    pub mode: Mode,
    pub owned: HashSet<(PathBuf, PathBuf)>,
    pub sources: Vec<PathBuf>,
    pub targets: Vec<Target>,
    pub pick: usize,
    pub agent: usize,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Change {
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub previous: String,
    #[serde(default)]
    pub origin: moving::Origin,
    #[serde(default)]
    pub mode: Mode,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub base: PathBuf,
    pub folder: PathBuf,
    pub version: String,
    pub info: String,
    pub ready: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    #[serde(default)]
    pub identity: String,
    #[serde(default)]
    pub group: String,
    pub id: String,
    pub time: u64,
    pub item: Change,
    pub state: String,
}
pub fn journal() -> PathBuf {
    home().join(".my-skills/history")
}
pub fn save(log: &Path, r: &Record) -> io::Result<()> {
    fs::create_dir_all(log)?;
    let tmp = log.join(format!("{}.tmp", r.id));
    fs::write(&tmp, serde_json::to_vec(r)?)?;
    fs::rename(tmp, log.join(format!("{}.json", r.id)))
}
pub fn unique() -> String {
    format!(
        "{}-{}",
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    )
}
pub fn resolve(base: &Path, folder: &Path) -> io::Result<PathBuf> {
    if !base.is_absolute()
        || base.canonicalize()? != base
        || !base.is_dir()
        || !folder.starts_with(base)
    {
        return Err(io::Error::other("目标根离线或已改变"));
    }
    let mut dir = base.to_owned();
    for part in folder.strip_prefix(base).unwrap().components() {
        let std::path::Component::Normal(segment) = part else {
            return Err(io::Error::other("非法路径"));
        };
        dir.push(segment);
        match dir.symlink_metadata() {
            Ok(_) => {
                dir = dir.canonicalize()?;
                if !dir.starts_with(base) || !dir.is_dir() {
                    return Err(io::Error::other("父级链接越界或不是目录"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(dir)
}
pub fn inspect(plan: &CopyPlan, roots: &Roots) -> Vec<Change> {
    let mut changes: Vec<Change> = vec![];
    let mut taken = HashMap::<String, usize>::new();
    for src in &plan.sources {
        let stamp = if roots.intersects(src) {
            Err("包内包含排除位置".into())
        } else {
            revision(src)
                .and_then(|hash| {
                    use std::io::Read;
                    let mut bytes = vec![];
                    fs::File::open(src.join("SKILL.md"))?
                        .take(8192)
                        .read_to_end(&mut bytes)?;
                    let (name, description) = catalog::header(&String::from_utf8_lossy(&bytes));
                    if name.is_empty() || description.is_empty() {
                        return Err(io::Error::other("技能头信息不完整，禁止分发"));
                    }
                    Ok(hash)
                })
                .map_err(|e| e.to_string())
        };
        for (idx, t) in plan.targets.iter().enumerate() {
            if plan
                .retry
                .as_ref()
                .is_some_and(|only| !only.contains(&(src.clone(), t.folder.clone())))
            {
                continue;
            }
            let mode = if matches!(plan.mode, Mode::Copy | Mode::Link) {
                plan.overrides.get(&idx).copied().unwrap_or(plan.mode)
            } else {
                plan.mode
            };
            let mut c = Change {
                origin: plan.origins.get(src).cloned().unwrap_or_default(),
                alias: String::new(),
                after: String::new(),
                previous: String::new(),
                mode,
                src: src.clone(),
                dst: t.folder.join(name(src)),
                base: t.base.clone(),
                folder: t.folder.clone(),
                version: stamp.clone().unwrap_or_default(),
                info: String::new(),
                ready: false,
            };
            let check = || -> io::Result<(PathBuf, String, bool)> {
                let hash = stamp.as_ref().map_err(|e| io::Error::other(e.clone()))?;
                let physical = resolve(&t.base, &t.folder)?;
                let dst = physical.join(src.file_name().ok_or(io::Error::other("无效来源"))?);
                if sources::managed(&dst)
                    || roots.intersects(&c.dst)
                    || roots.intersects(&dst)
                    || roots.blocks(src)
                    || physical.starts_with(src)
                    || src.starts_with(&dst) && &dst != src
                {
                    return Err(io::Error::other("排除范围或源与目标相互包含"));
                }
                if t.agent != catalog::CUSTOM
                    && !AGENTS[..=6].iter().chain([&AGENTS[SHARED]]).any(|a| {
                        !a.local.is_empty()
                            && (physical.ends_with(a.local) || physical.ends_with(a.global))
                    })
                {
                    return Err(io::Error::other("父级链接未指向已知技能目录"));
                }
                if mode == Mode::Move {
                    if c.origin.entry.as_os_str().is_empty() || t.agent == catalog::CUSTOM {
                        return Err(io::Error::other(
                            "请选独立、非托管的具体来源和目标，或改用复制",
                        ));
                    }
                    moving::validate(&c)?;
                }
                if mode == Mode::Link
                    && (!matches!(t.agent, 0..=3 | SHARED)
                        || src.starts_with(home().join(".codex/plugins"))
                        || src.starts_with(home().join(".claude/plugins")))
                {
                    return Err(io::Error::other("目标不支持链接或原件位于插件缓存"));
                }
                if mode == Mode::Convert {
                    if plan.owned.contains(&(dst.clone(), src.clone()))
                        && fs::read_link(&dst).as_ref().ok() == Some(src)
                    {
                        return Ok((dst, "解除本工具建立的单项链接并保存独立副本".into(), true));
                    }
                    return Err(io::Error::other("仅可转换本工具建立且仍指向此原件的链接"));
                }
                if dst.canonicalize().as_ref().ok() == Some(src) {
                    return Ok((dst, "已关联".into(), false));
                }
                if dst.is_symlink() {
                    return Ok((dst, "目标为其他链接，跳过".into(), false));
                }
                if dst.try_exists()? {
                    let info = if &revision(&dst)? == hash {
                        "完整内容相同 · 独立副本"
                    } else {
                        "同名内容不同 · 默认跳过"
                    };
                    return Ok((dst, info.into(), false));
                }
                if physical.is_dir()
                    && fs::read_dir(&physical)?.flatten().any(|e| {
                        e.file_name().to_string_lossy().to_lowercase() == name(src).to_lowercase()
                    })
                {
                    return Ok((dst, "大小写冲突 · 跳过".into(), false));
                }
                Ok((
                    dst,
                    if mode == Mode::Move {
                        "校验后撤下原入口"
                    } else if mode == Mode::Link {
                        "新增单项软链接 · 共用原件"
                    } else if physical.is_dir() {
                        "新增副本"
                    } else {
                        "新建技能目录并复制"
                    }
                    .into(),
                    true,
                ))
            };
            match check() {
                Err(e) => c.info = e.to_string(),
                Ok((dst, info, ready)) => {
                    c.dst = dst;
                    c.info = info;
                    c.ready = ready;
                    let key = c.dst.to_string_lossy().to_lowercase();
                    if let Some(idx) = taken.get(&key) {
                        let prior = &mut changes[*idx];
                        if prior.mode != c.mode {
                            prior.ready = false;
                            prior.info = "同一目录选择了不同操作，请统一动作".into();
                            c.ready = false;
                            c.info = prior.info.clone();
                        } else if prior.version == c.version
                            && (mode != Mode::Link || prior.src == c.src)
                        {
                            prior.info.push_str(" · 合并重复目标");
                            continue;
                        } else {
                            prior.ready = false;
                            prior.info = "多个来源争用，跳过".into();
                            c.ready = false;
                            c.info = prior.info.clone();
                        }
                    } else {
                        taken.insert(key, changes.len());
                    }
                }
            }
            changes.push(c)
        }
    }
    if plan.mode == Mode::Move {
        for c in &mut changes {
            if plan.targets.len() != 1 || c.info.contains("合并重复") {
                c.ready = false;
                c.info = "移动只允许一对一目标，不能合并来源".into();
            } else if c.ready {
                c.info = format!(
                    "校验目标后撤下{} {}",
                    if c.origin.link.is_some() {
                        "链接，保留原件"
                    } else {
                        "原目录"
                    },
                    brief(&c.origin.entry)
                )
            }
        }
    }
    changes
}
pub fn claim(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        let a = CString::new(src.as_os_str().as_encoded_bytes())?;
        let b = CString::new(dst.as_os_str().as_encoded_bytes())?;
        // Atomic no-clobber publication on the same volume.
        if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if dst.symlink_metadata().is_ok() {
            return Err(io::Error::other("目标已存在"));
        }
        fs::rename(src, dst)
    }
}
pub fn stage(c: &Change, id: &str) -> PathBuf {
    c.dst.with_file_name(format!(".my-skills-{id}"))
}
pub fn apply(log: &Path, r: &Record) -> io::Result<()> {
    let c = &r.item;
    save(log, r)?;
    if matches!(c.mode, Mode::Remove | Mode::Unlink) {
        return removal::remove(log, r);
    }
    if resolve(&c.base, &c.folder)?.join(c.dst.file_name().unwrap()) != c.dst
        || c.src.canonicalize()? != c.src
        || revision(&c.src)? != c.version
        || (if c.mode == Mode::Replace {
            revision(&c.dst)? != c.previous
        } else if c.mode == Mode::Convert {
            !links::is_original(c)
        } else {
            c.dst.symlink_metadata().is_ok()
        })
    {
        return Err(io::Error::other("预览后路径或内容改变，请重新检查"));
    }
    if c.mode == Mode::Move {
        moving::validate(c)?;
        if c.origin.link.is_none() {
            moving::backup(log, r)?;
        }
    }
    if c.mode == Mode::Link {
        return links::install(log, r);
    }
    let tmp = stage(c, &r.id);
    transfer::copy(&c.src, &c.base, &tmp)?;
    let result = (|| {
        if revision(&tmp)? != c.version
            || revision(&c.src)? != c.version
            || resolve(&c.base, &c.folder)?.as_path() != c.dst.parent().unwrap()
        {
            return Err(io::Error::other("写入期间路径或内容发生变化"));
        }
        if !c.alias.is_empty() {
            fs::write(
                tmp.join("SKILL.md"),
                conflict::rename_text(&c.src, &c.alias)?,
            )?;
            if revision(&tmp)? != c.after {
                return Err(io::Error::other("另存校验失败"));
            }
        }
        recovery::staged(log, r, &tmp)?;
        if c.mode == Mode::Replace {
            return conflict::replace(log, r, &tmp);
        }
        if c.mode == Mode::Convert {
            return links::convert(c, &tmp);
        }
        claim(&tmp, &c.dst)?;
        if c.mode == Mode::Move {
            moving::finish(r)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(tmp);
    }
    result
}
pub fn execute(log: &Path, items: Vec<Change>, cancel: &AtomicBool) -> Vec<Record> {
    let group = unique();
    let mut results = vec![];
    for item in items {
        let mut r = Record {
            identity: String::new(),
            group: group.clone(),
            id: unique(),
            item,
            time: refresh::now(),
            state: "执行中".into(),
        };
        r.state = if !r.item.ready {
            format!("跳过 · {}", r.item.info)
        } else if cancel.load(Ordering::Relaxed) {
            "已取消".into()
        } else {
            match apply(log, &r) {
                Ok(()) => "成功".into(),
                Err(_)
                    if r.item.mode == Mode::Move
                        && !moving::matches(&r.item, &r.item.origin.entry)
                        && log.join(&r.id).is_dir() =>
                {
                    "待恢复".into()
                }
                Err(e)
                    if (matches!(r.item.mode, Mode::Replace | Mode::Convert)
                        && !r.item.dst.is_symlink()
                        && !r.item.dst.exists())
                        || (r.item.mode == Mode::Remove
                            && !moving::matches(&r.item, &r.item.dst)
                            && log.join(&r.id).is_dir()) =>
                {
                    r.item.info = e.to_string();
                    "待恢复".into()
                }
                Err(e) => format!("失败 · {e}"),
            }
        };
        if r.state == "成功" && !matches!(r.item.mode, Mode::Remove | Mode::Unlink) {
            r.identity = recovery::identity(&r.item.dst).unwrap_or_default();
        }
        if let Err(e) = save(log, &r) {
            r.state.push_str(&format!(" · 记录保存失败 {e}"))
        }
        results.push(r)
    }
    results
}
