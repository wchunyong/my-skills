// A copy always claims a new destination. Never replace an existing entry or follow package links.
use std::{fs, io, path::Path};
pub fn copy(source: &Path, base: &Path, target: &Path) -> io::Result<()> {
    let root = source.canonicalize()?;
    let base = base.canonicalize()?;
    let mut dir = target.parent().ok_or(io::Error::other("无效的目标路径"))?;
    while !dir.exists() {
        dir = dir.parent().ok_or(io::Error::other("找不到目标目录"))?;
    }
    let resolved = dir.canonicalize()?;
    if !resolved.starts_with(&base) || resolved.starts_with(&root) {
        return Err(io::Error::other("目标超出所选范围或位于源目录内"));
    }
    if !root.join("SKILL.md").is_file() {
        return Err(io::Error::other("源技能已失效"));
    }
    let revision = crate::package::revision(&root)?;
    fs::create_dir_all(target.parent().unwrap())?;
    fs::create_dir(target).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            io::Error::other("目标已有同名项，未覆盖")
        } else {
            e
        }
    })?;
    if let Err(e) = copy_tree(&root, target).and_then(|_| {
        if crate::package::revision(target)? == revision {
            Ok(())
        } else {
            Err(io::Error::other("副本校验失败"))
        }
    }) {
        fs::remove_dir_all(target)?;
        return Err(e);
    }
    Ok(())
}
fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    for x in fs::read_dir(src)? {
        let x = x?;
        let ty = x.file_type()?;
        let path = dst.join(x.file_name());

        if ty.is_dir() {
            fs::create_dir(&path)?;
            copy_tree(&x.path(), &path)?
        } else if ty.is_file() {
            let mut from = fs::File::open(x.path())?;
            let mut to = fs::File::create_new(path)?;
            std::io::copy(&mut from, &mut to)?;
            to.set_permissions(from.metadata()?.permissions())?;
        } else {
            return Err(io::Error::other("包内包含链接或特殊文件，已停止复制"));
        }
    }
    Ok(())
}
