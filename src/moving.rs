use super::*;
use batch::{Change, Record, claim};
use package::revision;
use std::{fs, io};
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Origin {
    pub entry: PathBuf,
    pub link: Option<PathBuf>,
}
pub fn origins(data: &Catalog, scope: &Scope, roots: &Roots) -> HashMap<PathBuf, Origin> {
    let mut result = HashMap::new();
    for skill in &data.skills {
        let entries = skill
            .entries
            .iter()
            .filter(|e| e.matches(scope))
            .collect::<Vec<_>>();
        if let [entry] = &entries[..]
            && matches!(entry.agent, 0..=6 | catalog::SHARED)
            && history::writable(roots, &entry.path)
            && entry
                .project
                .as_ref()
                .is_none_or(|p| !data.offline.contains(p))
        {
            if entry.linked && !entry.path.is_symlink() {
                continue;
            }
            if !entry.linked && skill.entries.len() != 1 {
                continue;
            }
            result.insert(
                skill.path.clone(),
                Origin {
                    entry: entry.path.clone(),
                    link: fs::read_link(&entry.path).ok(),
                },
            );
        }
    }
    result
}
fn independent(p: &Path) -> bool {
    p.parent()
        .is_some_and(|dir| dir.canonicalize().is_ok_and(|x| x == dir))
}
pub fn matches(c: &Change, p: &Path) -> bool {
    if let Some(link) = &c.origin.link {
        fs::read_link(p).as_ref().ok() == Some(link)
    } else {
        revision(p).is_ok_and(|v| v == c.version)
    }
}
pub fn validate(c: &Change) -> io::Result<()> {
    let entry = &c.origin.entry;
    if !independent(entry) || entry.canonicalize()? != c.src || !matches(c, entry) {
        return Err(io::Error::other("源入口已变化或不独立"));
    }
    Ok(())
}
pub fn backup(log: &Path, r: &Record) -> io::Result<PathBuf> {
    let path = log.join(&r.id);
    fs::create_dir_all(log)?;
    fs::create_dir(&path)?;
    let backup = path.join("original");
    transfer::copy(&r.item.src, &path, &backup)?;
    if revision(&backup)? != r.item.version {
        return Err(io::Error::other("备份校验失败"));
    }
    Ok(backup)
}
pub fn detach(r: &Record) -> io::Result<()> {
    let c = &r.item;
    let entry = &c.origin.entry;
    let hold = entry.with_file_name(format!(".my-skills-source-{}", r.id));
    validate(c)?;
    claim(entry, &hold)?;
    let result = if !matches(c, &hold) {
        Err(io::Error::other("源内容在撤下期间改变"))
    } else if c.origin.link.is_some() {
        fs::remove_file(&hold)
    } else {
        fs::remove_dir_all(&hold)
    };
    if result.is_err() {
        let _ = claim(&hold, entry);
    }
    result
}
pub fn finish(r: &Record) -> io::Result<()> {
    let c = &r.item;
    if revision(&c.dst)? != c.version {
        return Err(io::Error::other("目标校验失败，保留来源"));
    }
    if let Err(err) = detach(r) {
        if matches(c, &c.origin.entry) && revision(&c.dst).is_ok_and(|v| v == c.version) {
            let tmp = batch::stage(c, &r.id);
            claim(&c.dst, &tmp)?;
            fs::remove_dir_all(tmp)?;
        }
        return Err(err);
    }
    Ok(())
}
pub fn restore(log: &Path, r: &Record, roots: &Roots) -> io::Result<()> {
    let c = &r.item;
    let entry = &c.origin.entry;
    if !history::writable(roots, entry) || !independent(entry) {
        return Err(io::Error::other("原位置未授权或目录已变化"));
    }
    if entry.symlink_metadata().is_ok() {
        if history::unresolved(r) && matches(c, entry) {
            return Ok(());
        }
        return Err(io::Error::other("原位置被占用，保留现状"));
    }
    if let Some(target) = &c.origin.link {
        if !c.src.is_dir() || roots.blocks(&c.src) {
            return Err(io::Error::other("链接原件已失效"));
        }
        links::create(target, entry)?;
        if entry.canonicalize().as_ref().ok() != Some(&c.src) {
            fs::remove_file(entry)?;
            return Err(io::Error::other("链接原件已改变"));
        }
        return Ok(());
    }
    let backup = log.join(&r.id).join("original");
    if revision(&backup)? != c.version {
        return Err(io::Error::other("恢复副本校验失败"));
    }
    let parent = entry.parent().unwrap();
    let tmp = parent.join(format!(".my-skills-restore-{}", r.id));
    transfer::copy(&backup, parent, &tmp)?;
    claim(&tmp, entry).inspect_err(|_| {
        let _ = fs::remove_dir_all(&tmp);
    })
}

pub fn fresh(mut roots: Roots, prior: &Catalog) -> Catalog {
    roots.shallow = true;
    for p in &prior.projects {
        roots.locations.insert(p.clone(), prior.locations(p));
    }
    catalog::discover(
        &home(),
        &roots,
        &AtomicBool::default(),
        &AtomicBool::default(),
        &mut |_, _| {},
    )
}
pub fn recheck(items: &mut [Change], roots: Roots, prior: &Catalog) {
    let live = fresh(roots, prior);
    for c in items
        .iter_mut()
        .filter(|c| c.ready && c.mode == batch::Mode::Replace)
    {
        if !live
            .skills
            .iter()
            .any(|s| s.path == c.dst && s.entries.len() == 1 && !s.linked())
        {
            c.ready = false;
            c.info = "原目标已变化或存在新引用".into();
        }
    }
    for c in items
        .iter_mut()
        .filter(|c| c.ready && matches!(c.mode, batch::Mode::Move | batch::Mode::Remove))
    {
        if !live.skills.iter().any(|s| {
            s.path == c.src
                && s.entries.iter().any(|e| e.path == c.origin.entry)
                && (c.origin.link.is_some() || s.entries.len() == 1)
        }) || (!live.offline.is_empty()
            || live
                .issues
                .iter()
                .any(|e| e.contains("Permission denied") || e.contains("Operation not permitted")))
            && c.origin.link.is_none()
        {
            c.ready = false;
            c.info = "原入口存在新引用、离线范围或权限缺口，保留来源".into();
        }
    }
}
