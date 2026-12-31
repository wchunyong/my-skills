use crate::catalog::name;
use cpui::{Bitmap, Color, Ui};
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct FileRow {
    pub path: PathBuf,
    pub dir: bool,
    pub link: bool,
}
pub fn children(root: &Path, dir: &Path) -> io::Result<Vec<FileRow>> {
    if !dir.canonicalize()?.starts_with(root) {
        return Err(io::Error::other("路径超出技能目录"));
    }
    let mut rows = vec![];
    for x in fs::read_dir(dir)? {
        let x = x?;
        let p = x.path();
        let ty = x.file_type()?;
        if matches!(name(&p).as_str(), ".git" | ".DS_Store") {
            continue;
        }
        rows.push(FileRow {
            path: p,
            dir: ty.is_dir(),
            link: ty.is_symlink(),
        })
    }
    rows.sort_by_cached_key(|r| {
        (
            name(&r.path) != "SKILL.md",
            !r.dir,
            name(&r.path).to_lowercase(),
        )
    });
    Ok(rows)
}

pub struct Document {
    pub size: u64,
    pub text: String,
    pub short: bool,
    pub blocks: Vec<Block>,
    pub image: Option<Bitmap>,
}
#[derive(Default)]
pub struct Block {
    style: u8,
    spans: Vec<(u8, String)>,
}
fn finish(block: &mut Block, out: &mut Vec<Block>) {
    if !block.spans.is_empty() {
        out.push(std::mem::take(block))
    }
}
fn markdown(text: &str) -> Vec<Block> {
    let body = if text.lines().next().is_some_and(|l| l.trim() == "---") {
        text.split_once("\n---")
            .map_or(text, |(_, v)| v.trim_start())
    } else {
        text
    };
    let mut out = vec![];
    let mut b = Block::default();
    let mut mode = 0;
    let mut list = vec![];
    for e in Parser::new(body) {
        match e {
            Event::Start(Tag::Heading { level, .. }) => {
                finish(&mut b, &mut out);
                b.style = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                finish(&mut b, &mut out);
                b.style = 4
            }
            Event::Start(Tag::List(start)) => list.push(start),
            Event::End(TagEnd::List(_)) => {
                list.pop();
            }
            Event::Start(Tag::Item) => {
                finish(&mut b, &mut out);
                let bullet = match list.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.  ", *n - 1)
                    }
                    _ => "•   ".into(),
                };
                b.spans.push((
                    2,
                    format!("{}{}", "    ".repeat(list.len().saturating_sub(1)), bullet),
                ))
            }
            Event::Start(Tag::Strong) => mode = 1,
            Event::Start(Tag::Link { .. }) => mode = 2,
            Event::End(TagEnd::Strong | TagEnd::Link) => mode = 0,
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock,
            ) => finish(&mut b, &mut out),
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => {
                b.spans.push((mode, t.into_string()))
            }
            Event::Code(t) => b.spans.push((3, t.into_string())),
            Event::SoftBreak => b.spans.push((0, " ".into())),
            Event::HardBreak => b.spans.push((0, "\n".into())),
            _ => {}
        }
    }
    finish(&mut b, &mut out);
    out
}
pub fn load(root: &Path, p: &Path) -> io::Result<Document> {
    if !p.canonicalize()?.starts_with(root) || p.is_symlink() || !p.is_file() {
        return Err(io::Error::other("仅预览技能包内的普通文件"));
    }
    let file = fs::File::open(p)?;
    let size = file.metadata()?.len();
    let ext = p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let image = matches!(ext.as_str(), "png" | "jpg" | "jpeg");
    let limit = if image { 8 * 1024 * 1024 } else { 512 * 1024 };
    let mut data = vec![];
    file.take(limit).read_to_end(&mut data)?;
    let mut doc = Document {
        size,
        short: size > limit,
        text: String::new(),
        blocks: vec![],
        image: None,
    };
    if image {
        if doc.short {
            return Err(io::Error::other("图片超过 8 MiB，请在文件管理器中查看"));
        }
        doc.image = Some(
            if ext == "png" {
                Bitmap::from_png(&data)
            } else {
                Bitmap::from_jpeg(&data)
            }
            .map_err(|_| io::Error::other("图片格式无效或尺寸过大"))?,
        );
    } else {
        if data.contains(&0) {
            return Err(io::Error::other("二进制文件，请在文件管理器中查看"));
        }
        doc.text = String::from_utf8_lossy(&data).into_owned();
        if matches!(ext.as_str(), "md" | "markdown") && size < 100_000 {
            doc.blocks = markdown(&doc.text)
        }
    }
    Ok(doc)
}
pub fn render(ui: &mut Ui<'_>, blocks: &[Block]) {
    let t = ui.theme();
    for b in blocks {
        let (size, lh, top) = match b.style {
            1 => (23, 33, 12),
            2 => (18, 28, 10),
            3 => (16, 25, 6),
            4 => (13, 21, 2),
            _ => (14, 23, 0),
        };
        ui.column()
            .w_fill()
            .mt(top)
            .when(b.style == 4, |c| c.p(12).rounded(6).bg(t.muted))
            .children(|ui| {
                ui.rich_text::<()>(|r| {
                    for (mode, text) in &b.spans {
                        if b.style == 4 {
                            r.text(text.trim_end_matches('\n'))
                                .mono()
                                .text_color(Color::hex(0xa8d6c6));
                        } else if b.style > 0 || *mode == 1 {
                            r.bold(text).text_color(t.foreground);
                        } else if *mode == 3 {
                            r.text(text).mono().text_color(Color::hex(0xe9bb83));
                        } else if *mode == 2 {
                            r.text(text).text_color(t.accent);
                        } else {
                            r.text(text).text_color(Color::hex(0xc0c8d6));
                        }
                    }
                })
                .text_size(size)
                .line_height(lh)
                .w_fill()
                .selectable();
            });
    }
}
