use super::*;
use batch::{Change, Record, claim, save, stage};
use std::{fs, io};
#[cfg(unix)]
pub fn create(src: &Path, dst: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(src, dst)
}
#[cfg(not(unix))]
pub fn create(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::other("平台暂不支持链接"))
}
pub fn is_original(c: &Change) -> bool {
    fs::read_link(&c.dst).is_ok_and(|target| target == c.src)
}
pub fn install(log: &Path, r: &Record) -> io::Result<()> {
    let c = &r.item;
    let tmp = stage(c, &r.id);
    fs::create_dir_all(c.dst.parent().unwrap())?;
    if batch::resolve(&c.base, &c.folder)? != c.dst.parent().unwrap() {
        return Err(io::Error::other("父级目录变化"));
    }
    save(log, r)?;
    create(&c.src, &tmp)?;
    claim(&tmp, &c.dst).inspect_err(|_| {
        let _ = fs::remove_file(tmp);
    })
}
pub fn convert(c: &Change, tmp: &Path) -> io::Result<()> {
    let old = tmp.with_extension("link");
    if !is_original(c) {
        return Err(io::Error::other("原链接改变"));
    }
    claim(&c.dst, &old)?;
    if !fs::read_link(&old).is_ok_and(|p| p == c.src) {
        let _ = claim(&old, &c.dst);
        return Err(io::Error::other("链接已改变"));
    }
    if let Err(e) = claim(tmp, &c.dst) {
        claim(&old, &c.dst)?;
        return Err(e);
    }
    fs::remove_file(old)
}
pub fn undo_link(log: &Path, r: &mut Record) -> io::Result<()> {
    let c = &r.item;
    let tmp = stage(c, &r.id);
    if !is_original(c) && !fs::read_link(&tmp).is_ok_and(|p| p == c.src) {
        return Err(io::Error::other("原链接已变化"));
    }
    r.state = "撤销中".into();
    save(log, r)?;
    if is_original(c) {
        claim(&c.dst, &tmp)?;
    }
    if fs::read_link(&tmp)? != c.src {
        let _ = claim(&tmp, &c.dst);
        return Err(io::Error::other("目标链接已更换"));
    }
    fs::remove_file(tmp)?;
    r.state = "已撤销".into();
    save(log, r)
}
