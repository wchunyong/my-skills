use super::*;
use batch::{Change, Mode, Record, claim};
use package::revision;
use std::{fs, io};
#[derive(Default)]
pub struct Conflict {
    pub row: Option<usize>,
    pub alias: String,
    pub diff: String,
    pub previous: Option<String>,
    pub error: String,
}
pub fn rename_text(src: &Path, new: &str) -> io::Result<String> {
    if new.is_empty()
        || new.len() > 64
        || new.starts_with('-')
        || new.ends_with('-')
        || new.contains("--")
        || !new
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(io::Error::other("请使用 1–64 位小写字母、数字和单个短横线"));
    }
    let file = src.join("SKILL.md");
    if file.is_symlink() || file.metadata()?.len() > 1024 * 1024 {
        return Err(io::Error::other("主文件过大或位于链接"));
    }
    let text = fs::read_to_string(file)?;
    let mut lines = text.split_inclusive('\n');
    let bad = || io::Error::other("无法可靠改写 name 字段");
    let first = lines.next().ok_or_else(bad)?;
    if first.trim() != "---" {
        return Err(bad());
    }
    let mut out = first.to_owned();
    let mut changed = false;
    for line in lines.by_ref() {
        if line.trim() == "---" && changed {
            out.push_str(line);
            out.extend(lines);
            return Ok(out);
        }
        if line.trim() == "---" {
            break;
        }
        if let Some(value) = line.strip_prefix("name:") {
            if changed || value.trim().is_empty() || value.contains(['#', '|', '>', '[', '{']) {
                return Err(bad());
            }
            out.push_str(&format!(
                "name: {new}{}",
                if line.ends_with("\r\n") { "\r\n" } else { "\n" }
            ));
            changed = true
        } else {
            out.push_str(line)
        }
    }
    Err(bad())
}
pub fn alternate(c: &mut Change, new: &str, roots: &Roots, used: &[Change]) -> io::Result<()> {
    let text = rename_text(&c.src, new)?;
    let dst = c.dst.with_file_name(new);
    let key = dst.to_string_lossy().to_lowercase();
    if roots.blocks(&dst)
        || dst.symlink_metadata().is_ok()
        || used
            .iter()
            .any(|v| v.dst.to_string_lossy().to_lowercase() == key)
    {
        return Err(io::Error::other("新名称已占用或不在授权范围"));
    }
    c.after = package::renamed(&c.src, &text)?;
    c.dst = dst;
    c.alias = new.into();
    c.ready = true;
    c.info = format!("另存 · 仅新目录和 name 改为 {new}，请核对脚本中的旧名称");
    Ok(())
}
pub fn replace(log: &Path, r: &Record, tmp: &Path) -> io::Result<()> {
    let c = &r.item;
    if c.dst.is_symlink() || revision(&c.dst)? != c.previous {
        return Err(io::Error::other("目标已变化"));
    }
    let mut old = r.clone();
    old.item.src = c.dst.clone();
    old.item.version = c.previous.clone();
    moving::backup(log, &old)?;
    let hold = tmp.with_extension("old");
    claim(&c.dst, &hold)?;
    if !revision(&hold).is_ok_and(|v| v == c.previous) {
        claim(&hold, &c.dst)?;
        return Err(io::Error::other("目标在备份期间改变"));
    }
    if let Err(e) = claim(tmp, &c.dst) {
        claim(&hold, &c.dst)?;
        return Err(e);
    }
    fs::remove_dir_all(hold)
}
pub fn restore(log: &Path, r: &Record, roots: &Roots) -> io::Result<()> {
    let mut old = r.clone();
    old.item.origin = moving::Origin {
        entry: r.item.dst.clone(),
        link: None,
    };
    old.item.version = r.item.previous.clone();
    moving::restore(log, &old, roots)
}
impl Client {
    pub fn conflict_ui(&mut self, ui: &mut Ui) {
        ui.dialog("conflict")
            .title("解决单项冲突")
            .w(620)
            .children(|ui| {
                let Some(index) = self.conflict.row else {
                    return;
                };
                let Some(items) = &self.batch.preview else {
                    return;
                };
                let Some(c) = items.get(index) else { return };
                ui.text(format!("{} → {}", brief(&c.src), brief(&c.dst)))
                    .w_fill()
                    .selectable();
                ui.text_input(&mut self.conflict.diff)
                    .read_only()
                    .multiline(8)
                    .w_fill()
                    .mono();
                ui.text_input(&mut self.conflict.alias)
                    .placeholder("另存目录名与 name，例如 review-local")
                    .w_fill();
                ui.text("另存只修改目录名和 name，正文与脚本需自行检查。替换会先备份旧目录。")
                    .w_fill()
                    .muted();
                ui.text(&self.conflict.error).w_fill();
                let mut next = c.clone();
                let mut resolved = false;
                ui.row().w_fill().gap(6).children(|ui| {
                    if c.info.contains("争用")
                        && !c.dst.exists()
                        && !c.dst.is_symlink()
                        && !items.iter().any(|x| x.ready && x.dst == c.dst)
                        && ui.button("采用此来源").outline().clicked()
                    {
                        next.ready = true;
                        next.info = "已选择此来源 · 新增副本".into();
                        resolved = true
                    }
                    if ui
                        .button(if c.ready {
                            "保留双方"
                        } else {
                            "保持跳过"
                        })
                        .ghost()
                        .clicked()
                    {
                        resolved = true
                    }
                    if ui.button("另存为副本").outline().clicked() {
                        match alternate(&mut next, &self.conflict.alias, &self.roots, items) {
                            Ok(()) => resolved = true,
                            Err(e) => self.conflict.error = e.to_string(),
                        }
                    }
                    let allowed = self.conflict.previous.is_some()
                        && !c.info.contains("争用")
                        && self.catalog.skills.iter().any(|s| {
                            s.path == c.dst
                                && s.entries.len() == 1
                                && !s.linked()
                                && matches!(s.entries[0].agent, 0..=6 | catalog::SHARED)
                        })
                        && history::writable(&self.roots, &c.dst);
                    if ui
                        .button("备份后替换")
                        .disabled(!allowed)
                        .outline()
                        .clicked()
                    {
                        next.previous = self.conflict.previous.clone().unwrap();
                        next.mode = Mode::Replace;
                        next.ready = true;
                        next.info = "已选择备份并替换旧副本".into();
                        resolved = true
                    }
                });
                if resolved {
                    self.batch.preview.as_mut().unwrap()[index] = next;
                    ui.close_dialog("conflict");
                    ui.open_dialog("copy")
                }
            });
    }
}
