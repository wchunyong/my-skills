use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    io::{self, Read},
};
#[derive(Debug, PartialEq, Eq)]
enum Item {
    File(u32, blake3::Hash),
    Dir,
    Link(PathBuf),
}
#[cfg(unix)]
fn mode(m: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o777
}
#[cfg(not(unix))]
fn mode(m: &fs::Metadata) -> u32 {
    u32::from(m.permissions().readonly())
}
fn manifest(root: &Path, strict: bool) -> io::Result<BTreeMap<PathBuf, Item>> {
    if root.is_symlink() || !root.is_dir() {
        return Err(io::Error::other("只支持标准目录包"));
    }
    let mut files = BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(root.join(&dir))? {
            let entry = entry?;
            let rel = dir.join(entry.file_name());
            let path = entry.path();
            let m = path.symlink_metadata()?;
            let item = if m.is_symlink() && !strict {
                Item::Link(fs::read_link(&path)?)
            } else if strict && (entry.file_name() == ".git" || m.is_symlink()) {
                return Err(io::Error::other(format!(
                    "包内链接或仓库 · {}",
                    rel.display()
                )));
            } else if m.is_dir() {
                stack.push(rel.clone());
                Item::Dir
            } else if m.is_file() {
                let mut hash = blake3::Hasher::new();
                hash.update_reader(fs::File::open(path)?)?;
                Item::File(mode(&m), hash.finalize())
            } else {
                return Err(io::Error::other(format!("特殊文件 · {}", rel.display())));
            };
            files.insert(rel, item);
        }
    }
    if strict && !matches!(files.get(Path::new("SKILL.md")), Some(Item::File(..))) {
        return Err(io::Error::other("缺少 SKILL.md"));
    }
    Ok(files)
}
pub fn revision(p: &Path) -> io::Result<String> {
    renamed(p, "")
}
pub fn renamed(p: &Path, text: &str) -> io::Result<String> {
    let mut digest = blake3::Hasher::new();
    for (rel, item) in manifest(p, true)? {
        let bytes = rel.as_os_str().as_encoded_bytes();
        digest
            .update(&(bytes.len() as u64).to_le_bytes())
            .update(bytes);
        if let Item::File(mode, hash) = item {
            let hash = if !text.is_empty() && rel == Path::new("SKILL.md") {
                blake3::hash(text.as_bytes())
            } else {
                hash
            };
            digest
                .update(b"F")
                .update(&mode.to_le_bytes())
                .update(hash.as_bytes());
        } else {
            digest.update(b"D");
        }
    }
    Ok(digest.finalize().to_hex().to_string())
}
fn text(p: &Path) -> Option<String> {
    if p.is_symlink() || !p.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(p)
        .ok()?
        .take(65537)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 65536 || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}
pub fn compare(left: &Path, right: &Path) -> io::Result<String> {
    let a = manifest(left, false)?;
    let b = manifest(right, false)?;
    if a == b {
        return Ok(format!("完整包一致 · {} 项 · 独立维护", a.len()));
    }
    let mut out = String::new();
    for rel in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (a.get(rel), b.get(rel));
        if x == y {
            continue;
        }
        let kind = match (x, y) {
            (None, _) => "仅右侧",
            (_, None) => "仅左侧",
            (Some(Item::File(m, _)), Some(Item::File(n, _))) if m != n => "权限变化",
            _ => "内容变化",
        };
        let _ = writeln!(out, "{kind}  {}", rel.display());
        if let (Some(Item::File(m, u)), Some(Item::File(n, v))) = (x, y) {
            if m != n {
                let _ = writeln!(out, "  {m:o} → {n:o}");
            }
            if u != v {
                if let (Some(l), Some(r)) = (text(&left.join(rel)), text(&right.join(rel))) {
                    let mut l = l.split_inclusive('\n');
                    let mut r = r.split_inclusive('\n');
                    for line in 1.. {
                        let (x, y) = (l.next(), r.next());
                        if x.is_none() && y.is_none() {
                            break;
                        }
                        if x != y {
                            if let Some(v) = x {
                                let _ = writeln!(out, "− {line}  {}", v.trim_end_matches('\n'));
                            }
                            if let Some(v) = y {
                                let _ = writeln!(out, "+ {line}  {}", v.trim_end_matches('\n'));
                            }
                        }
                        if out.len() > 100000 {
                            break;
                        }
                    }
                } else {
                    out.push_str("  二进制或超过 64 KiB，内容不同\n")
                }
            }
        } else if let (Some(Item::Link(l)), Some(Item::Link(r))) = (x, y) {
            let _ = writeln!(out, "  {} → {}", l.display(), r.display());
        }
        if out.len() > 100000 {
            out.push_str("…差异显示已截断");
            break;
        }
    }
    Ok(out)
}
#[derive(Default)]
pub struct Diff {
    pub other: Option<PathBuf>,
    pub output: String,
    pub generation: u64,
}
impl Client {
    pub fn compare_ui(&mut self, ui: &mut Ui) {
        ui.dialog("compare")
            .title("完整包比较 · 左侧为当前技能")
            .w(625)
            .children(|ui| {
                let Some(i) = self.selected else { return };
                let left = self.catalog.skills[i].path.clone();
                ui.text(brief(&left)).w_fill().selectable();
                let mut options = vec![(None, "选择另一个技能".to_owned())];
                let mut other: Vec<_> = self
                    .catalog
                    .skills
                    .iter()
                    .filter(|s| s.path != left)
                    .collect();
                other.sort_by_key(|s| s.title != self.catalog.skills[i].title);
                options.extend(
                    other
                        .into_iter()
                        .map(|s| (Some(s.path.clone()), brief(&s.path))),
                );
                ui.select(&mut self.diff.other, &options).w_fill();
                if ui
                    .button("比较全部文件")
                    .disabled(self.diff.other.is_none())
                    .outline()
                    .clicked()
                    && let Some(right) = self.diff.other.clone()
                {
                    self.diff.generation += 1;
                    let id = self.diff.generation;
                    self.diff.output = "比较中…".into();
                    self.task(ui).spawn(move || {
                        Update::Diff(id, compare(&left, &right).unwrap_or_else(|e| e.to_string()))
                    });
                }
                ui.text_input(&mut self.diff.output)
                    .read_only()
                    .multiline(14)
                    .w_fill()
                    .mono();
            });
    }
}
