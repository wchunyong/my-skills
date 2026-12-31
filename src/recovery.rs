use super::*;
use batch::{Mode, Record, claim, save, stage};
use package::revision;
use std::{fs, io};

pub fn backup_path(log: &Path, r: &Record) -> PathBuf {
    log.join(&r.id).join("original")
}
fn exists(p: &Path) -> io::Result<bool> {
    match p.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
pub fn interrupted(log: &Path, r: &mut Record, roots: &Roots) -> io::Result<bool> {
    let c = &r.item;
    let tmp = stage(c, &r.id);
    let output = if c.after.is_empty() {
        &c.version
    } else {
        &c.after
    };
    let undoing = r.state == "撤销中";
    if matches!(c.mode, Mode::Move | Mode::Remove) {
        let origin = &c.origin.entry;
        if !history::writable(roots, origin)
            || origin
                .parent()
                .is_none_or(|d| !d.canonicalize().is_ok_and(|q| q == d))
        {
            return Err(io::Error::other("需重新授权原入口"));
        }
        let pending = origin.with_file_name(format!(".my-skills-source-{}", r.id));
        if exists(&pending)? && !exists(origin)? {
            if !moving::matches(c, &pending) {
                return Err(io::Error::other(format!(
                    "保留未完成的原件，请核对 {}",
                    brief(&pending)
                )));
            }
            claim(&pending, origin)?;
        }
    }
    if matches!(c.mode, Mode::Replace | Mode::Convert) {
        let old = tmp.with_extension(if c.mode == Mode::Replace {
            "old"
        } else {
            "link"
        });
        let original = |p: &Path| {
            if c.mode == Mode::Replace {
                revision(p).is_ok_and(|v| v == c.previous)
            } else {
                fs::read_link(p).is_ok_and(|v| v == c.src)
            }
        };
        if exists(&old)? && !exists(&c.dst)? {
            if !original(&old) {
                return Err(io::Error::other(format!(
                    "旧副本变化，需核对 {}",
                    brief(&old)
                )));
            }
            claim(&old, &c.dst)?;
        }
        if original(&c.dst) {
            if exists(&tmp)? {
                if &revision(&tmp)? != output {
                    return Err(io::Error::other(format!("保留未完成写入 {}", brief(&tmp))));
                }
                fs::remove_dir_all(tmp)?;
            }
            r.state = "已撤销".into();
            save(log, r)?;
            return Ok(true);
        }
    }
    if c.mode == Mode::Unlink && moving::matches(c, &c.dst) {
        r.state = "已撤销".into();
        save(log, r)?;
        return Ok(true);
    }
    if matches!(c.mode, Mode::Copy | Mode::Link | Mode::Move) && !exists(&c.dst)? && !exists(&tmp)?
    {
        if c.mode == Mode::Move && !moving::matches(c, &c.origin.entry) {
            moving::restore(log, r, roots)?
        }
        r.state = "已撤销".into();
        save(log, r)?;
        return Ok(true);
    }
    if !undoing && matches!(c.mode, Mode::Copy | Mode::Move) && exists(&tmp)? && exists(&c.dst)? {
        return Err(io::Error::other(format!(
            "原目标已占用，请检查临时副本 {}",
            brief(&tmp)
        )));
    }
    Ok(false)
}
pub fn compare(r: &Record, roots: &Roots, data: &Catalog) -> io::Result<String> {
    if !history::writable(roots, &r.item.dst) {
        return Err(io::Error::other("请先恢复授权"));
    }
    let saved = backup_path(&batch::journal(), r);
    let from = if saved.is_dir() {
        saved
    } else if data.skills.iter().any(|s| s.path == r.item.src) {
        r.item.src.clone()
    } else {
        return Err(io::Error::other("无法访问原件"));
    };
    let diff = package::compare(&from, &r.item.dst)?;
    Ok(format!(
        "当前来源或备份 {}\n当前目标 {}\n{diff}",
        brief(&from),
        brief(&r.item.dst)
    ))
}
pub fn export(log: &Path, r: &Record, roots: &Roots, dir: &Path) -> io::Result<String> {
    let dir = dir.canonicalize()?;
    if !history::writable(roots, &dir)
        || sources::managed(&dir)
        || !catalog::AGENTS[..=6]
            .iter()
            .chain([&catalog::AGENTS[catalog::SHARED]])
            .any(|a| dir.ends_with(a.local) || dir.ends_with(a.global))
    {
        return Err(io::Error::other("只能另存到已授权的可写技能目录"));
    }
    let output = dir.join(format!("{}-restored-{}", name(&r.item.dst), refresh::now()));
    if roots.blocks(&output) {
        return Err(io::Error::other("目标已排除"));
    }
    let src = backup_path(log, r);
    let expected = if r.item.previous.is_empty() {
        &r.item.version
    } else {
        &r.item.previous
    };
    if &revision(&src)? != expected {
        return Err(io::Error::other("恢复副本校验失败"));
    }
    let mut item = r.item.clone();
    item.mode = Mode::Copy;
    item.src = src;
    item.dst = output.clone();
    item.base = dir.clone();
    item.folder = dir;
    item.version = expected.clone();
    item.previous.clear();
    item.info = "另存恢复副本".into();
    let row = batch::execute(log, vec![item], &AtomicBool::default()).remove(0);
    Ok(format!(
        "{} · {}\n保留备份内原有的调用名。",
        row.state,
        brief(&output)
    ))
}

pub fn identity(p: &Path) -> io::Result<String> {
    let m = p.symlink_metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!("{}:{}", m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        Ok(format!("{:?}", m.created()?))
    }
}
pub fn staged(log: &Path, r: &Record, p: &Path) -> io::Result<()> {
    let mut row = r.clone();
    row.identity = identity(p)?;
    save(log, &row)
}
