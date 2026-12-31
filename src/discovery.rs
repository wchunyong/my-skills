use super::*;
use cpui::FileDialog;

#[derive(Default)]
pub struct Discovery {
    pub paused: Arc<AtomicBool>,
    pub volumes: Vec<(PathBuf, bool)>,
    pub exclude: PathBuf,
    pub progress: String,
    pub incomplete: bool,
    pub before: HashSet<PathBuf>,
}
#[cfg(target_os = "macos")]
fn volumes() -> Vec<(PathBuf, bool)> {
    let mut roots = vec![(PathBuf::from("/"), true)];
    // getfsstat copies a mount table snapshot into our own buffer without probing sleeping disks.
    unsafe {
        let n = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if n > 0 {
            let mut entries: Vec<libc::statfs> = Vec::with_capacity(n as usize);
            let got = libc::getfsstat(
                entries.as_mut_ptr(),
                (n as usize * std::mem::size_of::<libc::statfs>()) as i32,
                libc::MNT_NOWAIT,
            );
            entries.set_len(got.clamp(0, n) as usize);
            for e in entries {
                let p = PathBuf::from(
                    std::ffi::CStr::from_ptr(e.f_mntonname.as_ptr())
                        .to_string_lossy()
                        .as_ref(),
                );
                if p.starts_with("/Volumes") && e.f_flags & libc::MNT_LOCAL as u32 != 0 {
                    roots.push((p, false))
                }
            }
        }
    }
    roots
}
#[cfg(not(target_os = "macos"))]
fn volumes() -> Vec<(PathBuf, bool)> {
    vec![(
        home()
            .ancestors()
            .last()
            .unwrap_or(Path::new("/"))
            .to_owned(),
        true,
    )]
}

impl Client {
    pub fn discovery_ui(&mut self, ui: &mut Ui) {
        if let Some([p]) = ui.file_dialog_result("parent") {
            if let Ok(p) = p.canonicalize() {
                if !self.discovery.volumes.iter().any(|(v, _)| *v == p) {
                    self.discovery.volumes.push((p, true))
                }
                ui.open_dialog("discover")
            } else {
                self.status = "无法访问所选位置".into()
            }
        }
        if let Some([p]) = ui.file_dialog_result("exclude")
            && let Ok(p) = p.canonicalize()
        {
            self.discovery.exclude = p;
            ui.open_dialog("exclude")
        }
        ui.dialog("exclude")
            .w(550)
            .title("排除目录及其子目录")
            .children(|ui| {
                let path = &self.discovery.exclude;
                ui.text(brief(path)).w_fill().selectable();
                ui.text("排除优先于独立授权。不会删除磁盘内容。以下项目与该范围重叠。")
                    .w_fill()
                    .muted();
                ui.scroll().h(150).w_fill().children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        for p in self
                            .catalog
                            .projects
                            .iter()
                            .chain(&self.roots.parents)
                            .filter(|p| p.starts_with(path) || path.starts_with(p))
                        {
                            ui.text(brief(p)).w_fill();
                        }
                    });
                });
                if ui.button("确认排除").primary().clicked() {
                    if !self.roots.excluded.contains(path) {
                        self.roots.excluded.push(path.clone())
                    }
                    self.persist(ui);
                    ui.close_dialog("exclude")
                }
            });
        ui.dialog("discover").title("选择项目扫描范围").w(555).children(|ui|{
            ui.text("只读取目录、项目边界和技能信息。系统可能要求额外授权，拒绝后会跳过该位置。").w_fill();
            ui.text("默认跳过系统、应用、隐藏目录、依赖和构建缓存，不跟随目录链接。其他卷需单独勾选。").w_fill().muted();
            ui.row().gap(8).children(|ui|{
                if ui.button("选择文件夹…").outline().clicked(){
                    ui.show_file_dialog("parent",FileDialog::open_folder());}
                if ui.button("全盘发现…").outline().clicked(){
                    self.discovery.volumes=volumes();
                }
            });
            ui.scroll().h(185).w_fill().children(|ui|{ui.column().w_fill().gap(5).children(|ui|{
                for (p,on) in &mut self.discovery.volumes{
                    ui.checkbox(on,if p.parent().is_none(){"启动卷 /".into()}else{brief(p)});
                }
                for p in &self.roots.parents{ui.text(format!("已授权  {}",brief(p))).muted().w_fill();}
                for p in &self.roots.excluded{ui.text(format!("已排除  {}",brief(p))).muted().w_fill();}
            });});
            ui.row().gap(8).justify_end().w_fill().children(|ui|{
                if ui.button("取消").ghost().clicked(){ui.close_dialog("discover")}
                if ui.button("授权并扫描").disabled(!self.discovery.volumes.iter().any(|v|v.1)).primary().clicked(){
                    for (p,on) in &self.discovery.volumes{
                        if *on&&!self.roots.parents.contains(p){self.roots.parents.push(p.clone());}
                    }
                    self.roots.parents.sort(); self.persist(ui);ui.close_dialog("discover")
                }
            });
        });
    }
    pub fn exclusions_ui(&mut self, ui: &mut Ui) {
        if ui.button("排除子目录…").outline().clicked() {
            ui.close_dialog("roots");
            ui.show_file_dialog("exclude", FileDialog::open_folder())
        }
        for p in self.roots.excluded.clone() {
            ui.row().gap(6).w_fill().children(|ui| {
                ui.text(format!("排除 · {}", brief(&p)))
                    .w_fill()
                    .truncate_middle();
                if ui.button("恢复扫描").small().clicked() {
                    self.roots.excluded.retain(|q| q != &p);
                    self.persist(ui);
                    ui.close_dialog("roots")
                }
            });
        }
    }
}
