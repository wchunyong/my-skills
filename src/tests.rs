use super::*;
use cpui::{Context, Offscreen};
use std::{
    fs,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn fixture(root: &Path, path: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.join("scripts")).unwrap();
    fs::write(p.join("SKILL.md"),"---\nname: review\ndescription: 用于项目的代码审查。\n---\n# 代码审查\n\n查看变更。\n\n## 规则\n\n- 先确认范围\n- 提交前检查 **测试** 和 `README.md`\n").unwrap();
    fs::write(p.join("scripts/run.py"), "print('test')").unwrap();
}
#[test]
fn nested_scopes() {
    let t = tempdir().unwrap();
    let h = t.path();
    fixture(h, ".agents/skills/global");
    fixture(h, "work/shop/.agents/skills/review");
    fixture(h, "work/shop/api/.agents/skills/eval");
    fixture(h, "work/notes/.claude/skills/notes");
    fixture(h, "work/templates/skills/demo");
    fs::create_dir(h.join("work/shop/.git")).unwrap();
    #[cfg(unix)]
    {
        fs::create_dir(h.join("work/shop/.claude")).unwrap();
        std::os::unix::fs::symlink("../.agents/skills", h.join("work/shop/.claude/skills"))
            .unwrap();
    }
    let data = catalog::scan(
        h,
        &Roots {
            parents: vec![h.join("work"), h.join("work/shop")],
            ..Roots::default()
        },
        &AtomicBool::default(),
    );
    assert_eq!(data.projects.len(), 2);
    assert_eq!(data.skills.len(), 4);
    assert_eq!(
        data.skills
            .iter()
            .filter(|s| s.matches(&Scope::Project(h.join("work/shop"))))
            .count(),
        2
    );
    #[cfg(unix)]
    assert_eq!(
        data.skills.iter().map(|s| s.entries.len()).sum::<usize>(),
        5
    );
}
#[test]
fn complete_copy_and_conflict() {
    let t = tempdir().unwrap();
    let h = t.path();
    fixture(h, "src");
    let s = h.join("src");
    let d = h.join("dest/review");
    transfer::copy(&s, h, &d).unwrap();
    assert!(d.join("scripts/run.py").is_file());
    fs::write(d.join("SKILL.md"), "local edit").unwrap();
    assert!(transfer::copy(&s, h, &d).is_err());
    assert_eq!(
        fs::read_to_string(d.join("SKILL.md")).unwrap(),
        "local edit"
    );
    assert!(transfer::copy(&s, h, &s.join("scripts/new")).is_err());
}
#[cfg(unix)]
#[test]
fn block_external_links() {
    let t = tempdir().unwrap();
    let h = t.path();
    fixture(h, "src");
    let s = h.join("src");
    let d = h.join("dest");
    std::os::unix::fs::symlink(h, s.join("outside")).unwrap();
    assert!(reader::load(&s, &s.join("outside/Cargo.toml")).is_err());
    assert!(transfer::copy(&s, h, &d).is_err());
    assert!(!d.exists());
}
fn snapshot(target: &Offscreen, out: &str) {
    let s = target.snapshot();
    let mut writer = png::Encoder::new(fs::File::create(out).unwrap(), s.width, s.height);
    writer.set_color(png::ColorType::Rgb);
    writer.set_depth(png::BitDepth::Eight);
    let bytes = s
        .pixels
        .iter()
        .flat_map(|n| {
            let [_, r, g, b] = n.to_be_bytes();
            [r, g, b]
        })
        .collect::<Vec<_>>();
    writer
        .write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
#[test]
#[ignore = "local UI preview"]
fn preview() {
    let start = Instant::now();
    let mut app = Client::new(Roots::default());
    let mut ctx = Context::new(palette());
    let mut target = Offscreen::new(1240., 806., 1.).unwrap();
    ctx.frame(&mut target, &mut app);
    println!("first frame {:?}", start.elapsed());
    for _ in 0..200 {
        ctx.frame(&mut target, &mut app);
        if app.doc.is_some() && !app.tree.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(3))
    }
    ctx.frame(&mut target, &mut app);
    println!("{} skills {:?}", app.catalog.skills.len(), start.elapsed());
    snapshot(&target, "target/preview.png");
}

fn ready(ctx: &mut Context, target: &mut Offscreen, app: &mut Client) {
    for _ in 0..60 {
        ctx.frame(target, app);
        thread::sleep(Duration::from_millis(1))
    }
}
fn click(ctx: &mut Context, target: &mut Offscreen, app: &mut Client, x: f32, y: f32) {
    ctx.input.pointer = Some((x, y));
    ctx.input.down = true;
    ctx.input.pressed = true;
    ctx.frame(target, app);
    ctx.input.down = false;
    ctx.input.released = true;
    ctx.frame(target, app);
    ready(ctx, target, app);
}
#[test]
fn browse_and_drop() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    fixture(&h, ".agents/skills/review");
    fixture(&h, "work/shop/.claude/skills/other");
    let roots = Roots {
        parents: vec![h.join("work")],
        ..Roots::default()
    };
    let mut app = Client::new(roots.clone());
    app.started = true;
    app.catalog = catalog::scan(&h, &roots, &app.stop);
    app.recount();
    app.rebuild();
    let mut ctx = Context::new(palette());
    let mut target = Offscreen::new(1240., 806., 1.).unwrap();
    ready(&mut ctx, &mut target, &mut app);
    click(&mut ctx, &mut target, &mut app, 306., 147.);
    assert_eq!(app.selected, Some(0));
    assert_eq!(app.rows.len(), 4);
    assert!(app.doc.is_some());
    click(&mut ctx, &mut target, &mut app, 314., 215.);
    assert_eq!(app.rows.len(), 5);
    click(&mut ctx, &mut target, &mut app, 338., 245.);
    assert!(app.file.ends_with("run.py"));
    assert_eq!(app.doc.as_ref().unwrap().text, "print('test')");
    click(&mut ctx, &mut target, &mut app, 76., 103.);
    assert_eq!(app.scope, Scope::Global);
    assert!(app.doc.as_ref().unwrap().text.contains("代码审查"));
    ctx.input.pointer = Some((300., 147.));
    ctx.input.down = true;
    ctx.input.pressed = true;
    ctx.frame(&mut target, &mut app);
    ctx.input.pointer = Some((240., 146.));
    ctx.frame(&mut target, &mut app);
    ctx.input.pointer = Some((80., 103.));
    ctx.frame(&mut target, &mut app);
    ctx.input.down = false;
    ctx.input.released = true;
    ctx.frame(&mut target, &mut app);
    ready(&mut ctx, &mut target, &mut app);
    assert!(app.plan.is_some());
    if std::env::var_os("CHECK_UI").is_some() {
        snapshot(&target, "target/drop.png");
    }
    assert!(!app.copying);
}

#[test]
fn search_1000_skills() {
    let mut app = Client::new(Roots::default());
    for i in 0..1000 {
        let title = format!("skill-{i:04}");
        app.catalog.skills.push(catalog::Skill {
            title: title.clone(),
            path: PathBuf::from(&title),
            description: String::new(),
            entries: vec![catalog::Entry {
                path: PathBuf::from(&title),
                project: None,
                agent: 0,
                linked: false,
            }],
            search: format!("{} workflow {title}", "local/skills/".repeat(8)),
        });
    }
    let start = Instant::now();
    app.recount();
    for q in ["s", "sk", "ski", "skill-", "skill-09", "skill-0999"] {
        app.query = q.into();
        app.rebuild();
    }
    assert_eq!(app.rows.len(), 1);
    println!(
        "1,000 entries, recount and six filters: {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() < Duration::from_secs(1));
}
#[test]
fn file_limits() {
    let t = tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let path = root.join("large.log");
    fs::write(&path, vec![b'x'; 1024 * 1024]).unwrap();
    let d = reader::load(&root, &path).unwrap();
    assert!(d.short);
    assert_eq!(d.text.len(), 512 * 1024);
    fs::write(&path, [0, 1, 2]).unwrap();
    assert!(reader::load(&root, &path).is_err());
}
#[test]
fn custom_system_and_flat_sources() {
    let h = tempdir().unwrap();
    let h = &h.path().canonicalize().unwrap();
    fixture(h, "external/tool");
    fixture(h, ".codex/skills/.system/readonly");
    fs::create_dir_all(h.join(".pi/agent/skills")).unwrap();
    fs::write(h.join(".pi/agent/skills/single.md"), "Skill").unwrap();
    let mut r = Roots::default();
    r.sources.push(sources::Source {
        path: h.join("external"),
        ..Default::default()
    });
    let c = catalog::scan(h, &r, &AtomicBool::default());
    assert_eq!(c.skills.len(), 3);
    assert_eq!(
        c.skills
            .iter()
            .filter(|s| s.matches(&Scope::Global))
            .count(),
        1
    );
    assert!(!sources::relative_ok("../../work"));
}

#[cfg(unix)]
#[test]
fn external_source_requires_consent() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    fixture(&h, "external/review");
    fs::create_dir_all(h.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(h.join("external/review"), h.join(".claude/skills/review")).unwrap();
    let mut r = Roots::default();
    let c = catalog::scan(&h, &r, &AtomicBool::default());
    assert!(c.skills.is_empty());
    assert!(c.issues.iter().any(|e| e.contains("未授权")));
    assert_eq!(c.pending.get(&h.join("external")), Some(&1));
    r.sources.push(sources::Source {
        path: h.join("external"),
        ..Default::default()
    });
    let c = catalog::scan(&h, &r, &AtomicBool::default());
    assert_eq!(c.skills[0].entries.len(), 2);
}

#[test]
fn deep_discovery_pause_cancel_and_exclude() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let work = h.join("work");
    let project = work.join("p/".repeat(60));
    fixture(&project, ".agents/skills/demo");
    fixture(&work, "skip/.claude/skills/demo");
    fixture(&work, "node_modules/no/.claude/skills/demo");
    fixture(&work, "templates/skills/candidate");
    fixture(
        &work,
        "templates/skills/candidate/example/.agents/skills/inner",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&work, work.join("loop")).unwrap();
    let r = Roots {
        parents: vec![work.clone(), work.join("skip")],
        excluded: vec![work.join("skip")],
        ..Default::default()
    };
    let stop = AtomicBool::default();
    let pause = AtomicBool::new(true);
    thread::scope(|scope| {
        let worker = scope.spawn(|| catalog::discover(&h, &r, &stop, &pause, &mut |_, _| {}));
        thread::sleep(Duration::from_millis(45));
        assert!(!worker.is_finished());
        stop.store(true, Ordering::Relaxed);
        assert!(worker.join().unwrap().projects.is_empty());
    });
    let result = catalog::scan(&h, &r, &AtomicBool::default());
    assert_eq!(result.projects, vec![project]);
    assert_eq!(
        result.candidates,
        vec![work.join("templates/skills/candidate")]
    );
    assert!(result.skipped > 0);
}
#[test]
fn project_lifecycle_and_stale_entries() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let work = h.join("work");
    for p in ["shop", "shop/nested", "other/shop"] {
        let root = work.join(p);
        fixture(&root, "api/.agents/skills/review");
        fs::write(root.join(".git"), "gitdir: stub").unwrap();
    }
    fixture(&work, "templates/skills/library");
    let mut roots = Roots {
        parents: vec![work.clone()],
        ..Default::default()
    };
    let run = |r: &Roots| catalog::scan(&h, r, &AtomicBool::default());
    let old = run(&roots);
    assert_eq!(old.projects.len(), 3);
    let shop = work.join("shop");
    assert_eq!(old.locations(&shop).len(), 2);
    roots.remember(&old);
    roots
        .associated
        .insert(old.candidates[0].clone(), Some(shop.clone()));
    fs::rename(work.join("other"), work.join("moved")).unwrap();
    fs::remove_dir_all(shop.join("api")).unwrap();
    let mut current = run(&roots);
    current.retain_offline(&old, &roots);
    assert!(current.offline.contains(&work.join("other/shop")));
    assert!(current.projects.contains(&shop));
    assert!(current.candidates.is_empty());
    assert_eq!(current.skills.len(), 4);
    roots.ignored.push(shop.clone());
    assert!(!run(&roots).projects.contains(&shop));
    roots.ignored.clear();
    roots.projects.push(shop.clone());
    assert!(run(&roots).projects.contains(&shop));
}
#[test]
fn known_sources_update_without_walking_parents() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let work = h.join("work");
    let project = work.join("app");
    fixture(&project, ".agents/skills/review");
    let mut r = Roots {
        parents: vec![work.clone()],
        ..Default::default()
    };
    let first = catalog::scan(&h, &r, &AtomicBool::default());
    r.remember(&first);
    let paths = refresh::paths(&h, &r, &first);
    let stamp = refresh::fingerprint(&paths);
    fixture(&project, ".claude/skills/second");
    fixture(&work, "new/.agents/skills/review");
    fs::remove_dir_all(project.join(".agents/skills/review")).unwrap();
    assert_ne!(refresh::fingerprint(&paths), stamp);
    r.shallow = true;
    let next = catalog::scan(&h, &r, &AtomicBool::default());
    assert_eq!(next.projects.len(), 1);
    assert_eq!(next.skills.len(), 1);
    assert!(next.skills[0].path.ends_with("second"));
    r.parents.clear();
    let mut revoked = catalog::scan(&h, &r, &AtomicBool::default());
    revoked.retain_offline(&first, &r);
    assert!(revoked.skills.is_empty());
}
#[test]
fn effective_scope_and_precedence() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let project = h.join("shop");
    fixture(&project, ".agents/skills/review");
    fixture(&project, "api/.agents/skills/test-api");
    fixture(&h, ".claude/skills/review");
    fixture(&project, ".claude/skills/review");
    let c = catalog::scan(
        &h,
        &Roots {
            projects: vec![project.clone()],
            ..Default::default()
        },
        &AtomicBool::default(),
    );
    let scope = Scope::Project(project.clone());
    let mut f = availability::Filter {
        effective: true,
        agent: Some(0),
        ..Default::default()
    };
    assert_eq!(f.classify(&c, &scope).len(), 1);
    f.cwd = Some(project.join("api"));
    assert_eq!(f.classify(&c, &scope).len(), 2);
    f.agent = Some(1);
    let states = f.classify(&c, &scope);
    assert_eq!(states.len(), 2);
    for (i, (rank, _)) in states {
        assert_eq!(
            rank,
            if c.skills[i].path.starts_with(&project) {
                2
            } else {
                1
            }
        )
    }
}
#[test]
fn scripts_are_part_of_the_package() {
    let t = tempdir().unwrap();
    let h = t.path();
    fixture(h, "one");
    fixture(h, "two");
    let (a, b) = (h.join("one"), h.join("two"));
    assert_eq!(
        package::revision(&a).unwrap(),
        package::revision(&b).unwrap()
    );
    fs::write(b.join("scripts/run.py"), "print('changed')").unwrap();
    let diff = package::compare(&a, &b).unwrap();
    assert!(diff.contains("scripts/run.py") && diff.contains("changed"));
    assert_ne!(
        package::revision(&a).unwrap(),
        package::revision(&b).unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(b.join("scripts/run.py"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(package::compare(&a, &b).unwrap().contains("权限变化"));
    }
}

fn batch_fixture(h: &Path) -> CopyPlan {
    let mut plan = CopyPlan::default();
    for key in ["one", "two", "three"] {
        fixture(h, &format!("src/{key}"));
        plan.sources.push(h.join("src").join(key));
    }
    for key in ["B", "C"] {
        fs::create_dir(h.join(key)).unwrap();
        plan.targets.push(batch::Target::new(Some(&h.join(key)), 0))
    }
    fixture(h, "B/.agents/skills/one");
    fixture(h, "C/.agents/skills/two");
    fs::write(h.join("C/.agents/skills/two/scripts/run.py"), "different").unwrap();
    plan
}
#[test]
fn batch_safe_only() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let plan = batch_fixture(&h);
    let items = batch::inspect(&plan, &Roots::default());
    assert_eq!(items.len(), 6);
    assert_eq!(items.iter().filter(|c| c.ready).count(), 4);
    let results = batch::execute(&h.join("log"), items, &AtomicBool::default());
    assert_eq!(results.iter().filter(|r| r.state == "成功").count(), 4);
    assert_eq!(
        fs::read_to_string(h.join("C/.agents/skills/two/scripts/run.py")).unwrap(),
        "different"
    );
    assert_eq!(
        batch::inspect(&plan, &Roots::default())
            .iter()
            .filter(|i| i.ready)
            .count(),
        0
    );
}
#[cfg(unix)]
#[test]
fn shared_destinations_and_stale_previews() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let mut plan = batch_fixture(&h);
    plan.targets.truncate(1);
    fs::create_dir(h.join("B/.claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", h.join("B/.claude/skills")).unwrap();
    plan.targets.push(batch::Target::new(Some(&h.join("B")), 1));
    let items = batch::inspect(&plan, &Roots::default());
    assert_eq!(items.len(), 3);
    fs::write(h.join("src/two/SKILL.md"), "changed").unwrap();
    fs::create_dir(h.join("B/.agents/skills/three")).unwrap();
    let result = batch::execute(&h.join("log"), items, &AtomicBool::default());
    assert_eq!(
        result
            .iter()
            .filter(|r| r.state.starts_with("失败"))
            .count(),
        2
    );
    assert!(!h.join("B/.agents/skills/two").exists());
}
#[test]
fn drag_selection_uses_visible_items() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    for i in 0..4 {
        fixture(&h, &format!(".agents/skills/s{i}"));
    }
    let mut app = Client::new(Default::default());
    app.catalog = catalog::scan(&h, &app.roots, &app.stop);
    app.rebuild();
    app.mark(0, false, false);
    app.mark(2, false, true);
    assert_eq!(app.payload(&app.catalog.skills[1].path).len(), 3);
    assert_eq!(app.payload(&app.catalog.skills[3].path).len(), 1);
    app.mark(1, true, false);
    assert_eq!(app.batch.marked.len(), 2);
}
#[test]
fn persisted_batch_undo_protects_edits_and_references() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let log = h.join("log");
    let plan = batch_fixture(&h);
    let roots = Roots {
        projects: vec![h.join("B"), h.join("C")],
        ..Default::default()
    };
    batch::execute(&log, batch::inspect(&plan, &roots), &AtomicBool::default());
    let mut records = history::read(&log);
    records.retain(|r| r.state == "成功");
    assert_eq!(records.len(), 4);
    let data = catalog::scan(&h, &roots, &AtomicBool::default());
    assert!(history::undo(&log, &mut records[0], &Roots::default(), &data).is_err());
    let changed = records[0].item.dst.join("scripts/run.py");
    fs::write(&changed, "changed").unwrap();
    assert!(history::undo(&log, &mut records[0], &roots, &data).is_err());
    assert_eq!(fs::read_to_string(&changed).unwrap(), "changed");
    fs::write(changed, "print('test')").unwrap();
    #[cfg(unix)]
    {
        let link = h.join("C/.agents/skills/new-link");
        std::os::unix::fs::symlink(&records[0].item.dst, &link).unwrap();
        let live = catalog::scan(&h, &roots, &AtomicBool::default());
        assert!(history::undo(&log, &mut records[0], &roots, &live).is_err());
        fs::remove_file(link).unwrap();
    }
    let status = history::undo_many(&log, records, roots, data);
    assert!(status.contains("已撤销 4"), "{status}");
    assert_eq!(fs::read_dir(h.join("B/.agents/skills")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(h.join("C/.agents/skills")).unwrap().count(), 1);
}
#[cfg(unix)]
#[test]
fn link_convert_and_undo() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let src = h.join("A/.agents/skills/x");
    let dst = h.join("B/.claude/skills/x");
    fixture(&h, "A/.agents/skills/x");
    fs::create_dir(h.join("B")).unwrap();
    let roots = Roots {
        projects: vec![h.join("B"), h.join("A")],
        ..Default::default()
    };
    let log = h.join("log");
    let run = |p: &CopyPlan| {
        batch::execute(&log, batch::inspect(p, &roots), &AtomicBool::default()).remove(0)
    };
    let mut plan = CopyPlan {
        mode: batch::Mode::Link,
        sources: vec![src.clone()],
        targets: vec![batch::Target::new(Some(&h.join("B")), 1)],
        ..Default::default()
    };
    let mut link = run(&plan);
    assert_eq!(link.state, "成功");
    assert!(dst.is_symlink());
    let scan = || catalog::scan(&h, &roots, &AtomicBool::default());
    assert_eq!(scan().skills[0].entries.len(), 2);
    plan.mode = batch::Mode::Convert;
    assert!(!run(&plan).item.ready);
    plan.owned.insert((dst.clone(), src.clone()));
    let mut convert = run(&plan);
    assert_eq!(convert.state, "成功");
    assert!(!dst.is_symlink());
    history::undo(&log, &mut convert, &roots, &scan()).unwrap();
    assert!(dst.is_symlink());
    history::undo(&log, &mut link, &roots, &scan()).unwrap();
    assert!(src.is_dir());
    assert!(!dst.is_symlink());
}
#[test]
fn move_rolls_back_on_detach_failure_and_restores() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    fixture(&h, "A/.agents/skills/review");
    fs::create_dir(h.join("B")).unwrap();
    let a = h.join("A");
    let b = h.join("B");
    let src = a.join(".agents/skills/review");
    let dst = b.join(".claude/skills/review");
    let roots = Roots {
        projects: vec![a.clone(), b.clone()],
        ..Default::default()
    };
    let scan = || catalog::scan(&h, &roots, &AtomicBool::default());
    let mut p = CopyPlan {
        mode: batch::Mode::Move,
        origins: moving::origins(&scan(), &Scope::Project(a.clone()), &roots),
        sources: vec![src.clone()],
        targets: vec![batch::Target::new(Some(&b), 1)],
        ..Default::default()
    };
    let log = h.join("log");
    let item = batch::inspect(&p, &roots).remove(0);
    assert!(item.ready, "{}", item.info);
    fs::create_dir(src.with_file_name(".my-skills-source-1")).unwrap();
    let failed = batch::Record {
        identity: String::new(),
        id: "1".into(),
        group: "test".into(),
        time: refresh::now(),
        item,
        state: "执行中".into(),
    };
    assert!(batch::apply(&log, &failed).is_err());
    assert!(src.is_dir());
    assert!(!dst.exists());
    fs::create_dir(&dst).unwrap();
    assert!(batch::apply(&log, &failed).is_err());
    assert!(src.is_dir());
    fs::remove_dir(&dst).unwrap();
    let mut record =
        batch::execute(&log, batch::inspect(&p, &roots), &AtomicBool::default()).remove(0);
    assert_eq!(record.state, "成功");
    assert!(!src.exists());
    assert!(dst.is_dir());
    history::undo(&log, &mut record, &roots, &scan()).unwrap();
    assert!(src.join("scripts/run.py").is_file());
    assert!(!dst.exists());
    p.targets.push(batch::Target::new(Some(&b), 3));
    assert!(batch::inspect(&p, &roots).iter().all(|c| !c.ready));
}
#[test]
fn save_as_and_replace_undo() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let plan = batch_fixture(&h);
    let log = h.join("log");
    let roots = Roots {
        projects: vec![h.join("B"), h.join("C")],
        ..Default::default()
    };
    let items = batch::inspect(&plan, &roots);
    let c = items.iter().find(|c| c.info.contains("同名")).unwrap();
    let mut alternate = c.clone();
    assert!(conflict::alternate(&mut alternate, "../bad", &roots, &items).is_err());
    conflict::alternate(&mut alternate, "extra-review", &roots, &items).unwrap();
    let mut replacement = c.clone();
    replacement.mode = batch::Mode::Replace;
    replacement.ready = true;
    replacement.previous = package::revision(&c.dst).unwrap();
    let mut records = batch::execute(&log, vec![alternate, replacement], &AtomicBool::default());
    assert!(records.iter().all(|r| r.state == "成功"), "{records:?}");
    let new = fs::read_to_string(records[0].item.dst.join("SKILL.md")).unwrap();
    assert!(new.contains("name: extra-review") && new.contains("代码审查"));
    let script = c.dst.join("scripts/run.py");
    fs::write(&script, "edited").unwrap();
    assert!(history::undo(&log, &mut records[1], &roots, &Catalog::default()).is_err());
    fs::write(&script, "print('test')").unwrap();
    for record in &mut records {
        history::undo(&log, record, &roots, &Catalog::default()).unwrap()
    }
    assert_eq!(fs::read_to_string(script).unwrap(), "different");
}
#[cfg(unix)]
#[test]
fn removal_distinguishes_links_and_actual_directories() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let project = h.join("project");
    fixture(&project, ".agents/skills/demo");
    let src = project.join(".agents/skills/demo");
    let broken = project.join(".agents/skills/broken");
    std::os::unix::fs::symlink("/not-here-skill", &broken).unwrap();
    let roots = Roots {
        projects: vec![project.clone()],
        ..Default::default()
    };
    let scan = || catalog::scan(&h, &roots, &AtomicBool::default());
    let data = scan();
    let log = h.join("log");
    let run = |e: &catalog::Entry| {
        batch::execute(
            &log,
            vec![removal::inspect(e).unwrap()],
            &AtomicBool::default(),
        )
        .remove(0)
    };
    let mut record = run(&data.broken[0]);
    assert!(!broken.is_symlink());
    history::undo(&log, &mut record, &roots, &scan()).unwrap();
    assert!(broken.is_symlink());
    let entry = &data.skills[0].entries[0];
    assert!(!removal::allowed(entry, 2, &Scope::All, &roots));
    let mut record = run(entry);
    assert_eq!(record.state, "成功");
    assert!(!src.exists());
    history::undo(&log, &mut record, &roots, &scan()).unwrap();
    assert!(src.is_dir());
}
#[test]
fn placement_rules_and_compact_ui() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let p = h.join("app");
    fixture(&p, ".agents/skills/review");
    fixture(&p, "api/.agents/skills/other");
    fs::create_dir_all(p.join(".pi/skills")).unwrap();
    let roots = Roots {
        projects: vec![p.clone()],
        ..Default::default()
    };
    let c = catalog::scan(&h, &roots, &AtomicBool::default());
    let plan = CopyPlan {
        sources: vec![p.join(".agents/skills/review")],
        targets: vec![batch::Target::new(Some(&p), 3)],
        ..Default::default()
    };
    let items = batch::inspect(&plan, &roots);
    assert!(!distribute::safe_drop(&plan, &items, &c));
    let mut app = Client::new(roots);
    app.started = true;
    app.catalog = c;
    app.scope = Scope::Project(p.clone());
    app.batch.expanded = Some(p);
    app.recount();
    app.rebuild();
    let mut ctx = Context::new(palette());
    let mut target = Offscreen::new(930., 580., 1.).unwrap();
    ready(&mut ctx, &mut target, &mut app);
    if std::env::var_os("CHECK_UI").is_some() {
        snapshot(&target, "target/compact.png");
    }
}
#[test]
fn interrupted_replace_and_preserve_new_directory() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    let log = h.join("log");
    let plan = batch_fixture(&h);
    let roots = Roots {
        projects: vec![h.join("B"), h.join("C")],
        ..Default::default()
    };
    let items = batch::inspect(&plan, &roots);
    let mut c = items
        .iter()
        .find(|c| c.info.contains("同名"))
        .unwrap()
        .clone();
    c.mode = batch::Mode::Replace;
    c.previous = package::revision(&c.dst).unwrap();
    c.ready = true;
    let r = batch::Record {
        id: "98765".into(),
        item: c,
        group: String::new(),
        identity: String::new(),
        time: 0,
        state: "执行中".into(),
    };
    batch::save(&log, &r).unwrap();
    let stage = batch::stage(&r.item, &r.id);
    transfer::copy(&r.item.src, &r.item.base, &stage).unwrap();
    batch::claim(&r.item.dst, &stage.with_extension("old")).unwrap();
    let mut interrupted = history::read(&log).remove(0);
    history::undo(&log, &mut interrupted, &roots, &Catalog::default()).unwrap();
    assert_eq!(package::revision(&r.item.dst).unwrap(), r.item.previous);
    assert!(!stage.exists());
    let mut record = batch::execute(
        &log,
        vec![items.iter().find(|c| c.ready).unwrap().clone()],
        &AtomicBool::default(),
    )
    .remove(0);
    let dst = record.item.dst.clone();
    fs::rename(&dst, h.join("replaced")).unwrap();
    transfer::copy(&record.item.src, &record.item.base, &dst).unwrap();
    assert!(history::undo(&log, &mut record, &roots, &Catalog::default()).is_err());
    assert!(dst.is_dir());
}
#[test]
fn thousand_projects_while_discovery_paused() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let work = h.join("work");
    fs::create_dir_all(&work).unwrap();
    let mut app = Client::new(Roots {
        parents: vec![work],
        ..Default::default()
    });
    for i in 0..1000 {
        let p = h.join(format!("work/project-{i:04}"));
        let path = p.join(".agents/skills").join(format!("tool-{i:04}"));
        app.catalog.projects.push(p.clone());
        app.catalog.skills.push(catalog::Skill {
            title: name(&path),
            description: String::new(),
            search: path.display().to_string(),
            path: path.clone(),
            entries: vec![catalog::Entry {
                agent: catalog::SHARED,
                path,
                linked: false,
                project: Some(p),
            }],
        });
    }
    let pause = AtomicBool::new(true);
    let stop = AtomicBool::default();
    let r = app.roots.clone();
    thread::scope(|s| {
        let worker = s.spawn(|| catalog::discover(&h, &r, &stop, &pause, &mut |_, _| {}));
        let start = Instant::now();
        app.recount();
        app.query = "tool-0999".into();
        app.rebuild();
        assert_eq!(app.rows.len(), 1);
        assert_eq!(app.locations.len(), 1000);
        app.started = true;
        app.scanning = true;
        let mut ctx = Context::new(palette());
        let mut target = Offscreen::new(1240., 806., 1.).unwrap();
        ctx.frame(&mut target, &mut app);
        let elapsed = start.elapsed();
        pause.store(false, Ordering::Relaxed);
        worker.join().unwrap();
        println!("1,000 projects and skills: recount, search and offscreen frame {elapsed:?}");
        assert!(elapsed < Duration::from_secs(1));
    });
}
#[test]
fn mixed_target_operations_and_failed_retry() {
    let t = tempdir().unwrap();
    let h = t.path().canonicalize().unwrap();
    let mut p = batch_fixture(&h);
    p.sources = vec![h.join("src/three")];
    p.overrides.insert(1, batch::Mode::Link);
    let items = batch::inspect(&p, &Roots::default());
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].mode, batch::Mode::Copy);
    assert_eq!(items[1].mode, batch::Mode::Link);
    let mut duplicate = p.clone();
    duplicate.targets[1] = duplicate.targets[0].clone();
    assert!(
        batch::inspect(&duplicate, &Roots::default())
            .iter()
            .all(|i| !i.ready)
    );
    p.retry = Some(HashSet::from([(
        items[1].src.clone(),
        items[1].folder.clone(),
    )]));
    let retry = batch::inspect(&p, &Roots::default());
    assert_eq!(retry.len(), 1);
    assert_eq!(retry[0].dst, items[1].dst);
}

#[test]
fn volume_grants_and_excluded_package_resources() {
    let tmp = tempdir().unwrap();
    let h = tmp.path().canonicalize().unwrap();
    fixture(&h, "app/.agents/skills/review");
    let src = h.join("app/.agents/skills/review");
    let r = Roots {
        projects: vec![h.join("app")],
        excluded: vec![src.join("scripts")],
        ..Default::default()
    };
    let plan = CopyPlan {
        targets: vec![batch::Target::new(Some(&h.join("app")), 1)],
        sources: vec![src.clone()],
        ..Default::default()
    };
    assert!(
        catalog::scan(&h, &r, &AtomicBool::default())
            .skills
            .is_empty()
    );
    assert!(!batch::inspect(&plan, &r)[0].ready);
    let mut scopes = Roots {
        parents: vec![PathBuf::from("/")],
        ..Default::default()
    };
    let project = Path::new("/Volumes/Portable/work");
    assert!(!scopes.permits(project));
    scopes.parents.push("/Volumes/Portable".into());
    assert!(scopes.permits(project));
    fs::write(src.join("SKILL.md"), "not a package").unwrap();
    assert!(!batch::inspect(&plan, &Roots::default())[0].ready);
}
