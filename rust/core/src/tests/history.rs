use super::tabs::{mode, Dir};
use crate::history::*;
use crate::split::Axis;
use crate::tabs::{load, save};
use crate::*;
use std::fs;
use std::path::Path;

fn entry(s: &Store) -> Entry {
    let split = |axis, ratio, a, b| Panes::Split { axis, ratio, a: Box::new(a), b: Box::new(b) };
    Entry {
        id: s.new_id(), title: "zsh — ~".into(), name: Some("a\tb\\n".into()), color: Some(TabColor::Red), pinned: false, tab_group: Some("Wag\tgi".into()),
        layout: split(Axis::Horizontal, 0.3, Panes::One(0), split(Axis::Vertical, 0.625, Panes::One(2), Panes::One(1))),
        panes: vec![SavedPane { directory: Some("/con espacio\n".into()), command: Some("npm test".into()) }, SavedPane::default(), SavedPane { directory: None, command: Some("ls".into()) }],
        updated: 1000, closed: None, group: "a".into(), order: 0, by_app: false,
    }
}
fn one(s: &Store, closed: Option<i64>, group: &str, order: usize) -> Entry {
    Entry { name: None, layout: Panes::One(0), panes: vec![SavedPane::default()], closed, group: group.into(), order, ..entry(s) }
}
fn put(s: &Store, e: &Entry, text: &str) {
    let mut t = vec![Some(text.to_string())];
    t.resize(e.panes.len(), Some(String::new()));
    s.save(e, &t).unwrap()
}
fn ids(v: &[Entry]) -> Vec<&str> {
    v.iter().map(|e| e.id.as_str()).collect()
}
fn everything(d: &Path) -> String {
    let mut s = String::new();
    for f in fs::read_dir(d).unwrap().flatten() {
        if f.path().is_dir() { s += &everything(&f.path()) } else { s += &fs::read_to_string(f.path()).unwrap() }
    }
    s
}

#[test]
fn a_tab_comes_back_as_it_was() {
    let d = Dir::new();
    let dir = d.0.join("history");
    let s = Store::open(&dir).unwrap();
    let e = entry(&s);
    s.save(&e, &[Some("cero".into()), Some("uno".into()), Some("dos".into())]).unwrap();
    s.save(&e, &[None, Some("UNO".into()), None]).unwrap();
    assert_eq!(s.get(&e.id), Some(e.clone()));
    assert_eq!([0, 1, 2, 3].map(|i| s.text(&e.id, i)), [Some("cero".into()), Some("UNO".into()), Some("dos".into()), None]);
    assert_eq!((mode(&dir), mode(&dir.join(&e.id)), mode(&dir.join(&e.id).join("info")), mode(&dir.join(&e.id).join("0.ansi"))), (0o700, 0o700, 0o600, 0o600));
    // Al quitar paneles no queda su texto.
    let fewer = Entry { layout: Panes::One(0), panes: vec![SavedPane::default()], ..e.clone() };
    s.save(&fewer, &[None]).unwrap();
    assert!(s.text(&e.id, 1).is_none() && !everything(&dir).contains("UNO"));
}
#[test]
fn open_tabs_of_a_living_app_are_not_history() {
    let d = Dir::new();
    let a = Store::open(&d.0).unwrap();
    let (x, y) = (one(&a, None, "", 1), one(&a, None, "", 0));
    put(&a, &x, "x");
    put(&a, &y, "y");
    let b = Store::open(&d.0).unwrap();
    assert!(a.closed().is_empty() && b.closed().is_empty() && b.last_session().is_empty());
    b.clear().unwrap();
    b.prune(i64::MAX / 2, 1, 0);
    assert!(b.get(&x.id).is_some() && b.reopenable(&x.id).is_none() && a.reopenable(&x.id).is_none());
    // Sin llegar a cerrarlas: como tras un cuelgue.
    drop(a);
    let v = b.closed();
    assert_eq!(ids(&v), [&y.id, &x.id]);
    assert!(v.iter().all(|e| e.by_app && e.closed == Some(1000)) && b.last_group() == v && b.last_session() == v);
    assert_eq!(b.reopenable(&x.id).as_ref(), v.get(1));
    // Al reabrirlas son de esta ejecución.
    put(&b, &x, "x");
    assert_eq!(ids(&b.closed()), [&y.id]);
    put(&b, &y, "y");
    assert!(b.closed().is_empty() && b.last_session().is_empty() && b.last_group().is_empty());
}
#[test]
fn after_a_crash_an_idle_tab_closed_when_the_app_died() {
    let d = Dir::new();
    let now = 1_798_300_000i64;
    let a = Store::open(&d.0).unwrap();
    let e = Entry { updated: now - 40 * 86_400, ..one(&a, None, "", 0) };
    put(&a, &e, "x");
    let mark = fs::read_dir(&d.0).unwrap().flatten().map(|f| f.path()).find(|p| p.is_file()).unwrap();
    drop(a);
    // Tras un cuelgue queda la marca, sin cerrojo y con la hora en que se supo por última vez de ella.
    let f = fs::File::create(&mark).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(now as u64 - 7200)).unwrap();
    let b = Store::open(&d.0).unwrap();
    for _ in 0..2 {
        assert_eq!(b.closed().iter().map(|e| (e.closed, e.by_app)).collect::<Vec<_>>(), [(Some(now - 7200), true)]);
        assert_eq!(ids(&b.last_session()), [&e.id]);
        b.prune(now, 30, 1 << 30)
    }
    assert!(!mark.exists());
}
#[test]
fn a_living_app_leaves_word() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let mark = fs::read_dir(&d.0).unwrap().flatten().next().unwrap().path();
    fs::File::open(&mark).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    s.touch();
    assert!(fs::metadata(&mark).unwrap().modified().unwrap().elapsed().unwrap().as_secs() < 60);
}
#[test]
fn half_written_text_does_not_stay() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let e = one(&s, None, "", 0);
    put(&s, &e, "x");
    fs::write(d.0.join(&e.id).join(".0.ansi.99999"), "secreto").unwrap();
    s.save(&e, &[None]).unwrap();
    assert!(!everything(&d.0).contains("secreto") && s.text(&e.id, 0) == Some("x".into()));
}
#[test]
fn what_closed_together_comes_back_together() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let (a, b, c, old) = (one(&s, Some(50), "b", 0), one(&s, Some(50), "b", 1), one(&s, Some(50), "a", 0), one(&s, Some(9), "c", 0));
    for e in [&old, &b, &c, &a] {
        put(&s, e, "")
    }
    assert_eq!(ids(&s.closed()), [&a.id, &b.id, &c.id, &old.id]);
    assert_eq!(ids(&s.last_group()), [&a.id, &b.id]);
}
#[test]
fn the_last_session_is_the_previous_run() {
    let d = Dir::new();
    let first = Store::open(&d.0).unwrap();
    put(&first, &Entry { by_app: true, ..one(&first, Some(10), "a", 0) }, "");
    drop(first);
    let second = Store::open(&d.0).unwrap();
    let (kept, single, pinned) = (Entry { by_app: true, ..one(&second, Some(30), "b", 0) }, one(&second, Some(20), "c", 0), Entry { by_app: true, pinned: true, ..one(&second, Some(30), "b", 1) });
    for e in [&kept, &single, &pinned] {
        put(&second, e, "")
    }
    drop(second);
    let third = Store::open(&d.0).unwrap();
    assert_eq!(ids(&third.last_session()), [&kept.id]);
    // Cerrar algo ahora no lo cambia.
    put(&third, &one(&third, Some(99), "d", 0), "");
    assert_eq!(ids(&third.last_session()), [&kept.id]);
}
#[test]
fn search_ignores_case_and_codes() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let e = entry(&s);
    put(&s, &e, &format!("NPM viejo\r\n{}Ñandú np\x1b[31mm te\x1b[0mXt aquí\r\notra", "x".repeat(300)));
    let find = |q: &str| s.find(&e.id, q);
    assert_eq!(find("Npm TEXT"), Some(format!("{} aquí", "x".repeat(34) + "Ñandú npm teXt").trim_start().into()));
    assert_eq!(find("ñandÚ").map(|l| l.contains("Ñandú")), Some(true));
    assert_eq!((find("npm test").as_deref(), find("ESPACIO").as_deref(), find("a\tB").as_deref()), (Some("npm test"), Some("/con espacio\n"), Some("a\tb\\n")));
    assert_eq!((find("31m"), find("no está")), (None, None));
}
#[test]
fn damaged_entries_do_not_hide_the_rest() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let good = one(&s, Some(5), "a", 0);
    put(&s, &good, "");
    let whole = fs::read_to_string(d.0.join(&good.id).join("info")).unwrap();
    for (i, bad) in ["", "basura", &whole[..whole.len() - 30], &whole.replace("layout\t0", "layout\t1"), &whole.replace("layout\t0", "layout\th0.5 0 0"), &whole.replace("layout\t0", "layout\th7 0 1")].iter().enumerate() {
        fs::create_dir(d.0.join(format!("bad-{i}"))).unwrap();
        fs::write(d.0.join(format!("bad-{i}/info")), bad).unwrap();
        fs::write(d.0.join(format!("bad-{i}/0.ansi")), "secreto").unwrap();
    }
    fs::create_dir(d.0.join("bad-9")).unwrap();
    assert_eq!(s.closed(), [good]);
}
#[test]
fn ids_never_leave_the_folder() {
    let d = Dir::new();
    let s = Store::open(&d.0.join("history")).unwrap();
    fs::create_dir(d.0.join("fuera")).unwrap();
    fs::write(d.0.join("fuera/info"), "x").unwrap();
    for bad in ["../fuera", "/etc", "", "a/b", ".", "..", "A", &"a".repeat(65)] {
        assert!(s.get(bad).is_none() && s.text(bad, 0).is_none() && s.delete(bad).is_err(), "{bad}");
        assert!(s.save(&Entry { id: bad.into(), ..entry(&s) }, &[]).is_err());
    }
    assert!(d.0.join("fuera/info").exists());
}
#[test]
fn old_and_large_history_goes_first() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let now = 100 * 86_400;
    let at = |days: i64| one(&s, Some(now - days * 86_400), &days.to_string(), 0);
    let (e31, e29, e2, e1, open) = (at(31), at(29), at(2), at(1), one(&s, None, "", 0));
    let big = "x".repeat(10_000);
    for e in [&e31, &e29, &e2, &e1, &open] {
        put(&s, e, &big)
    }
    fs::write(d.0.join(&e31.id).join("ajeno"), "mío").unwrap();
    fs::write(d.0.join("nota.txt"), "mía").unwrap();
    s.prune(now, 30, 1 << 30);
    assert_eq!(ids(&s.closed()), [&e1.id, &e2.id, &e29.id]);
    assert!(d.0.join(&e31.id).join("ajeno").exists() && !d.0.join(&e31.id).join("0.ansi").exists());
    s.prune(now, 30, 32_000);
    assert_eq!(ids(&s.closed()), [&e1.id, &e2.id]);
    s.prune(now, 30, 0);
    assert!(s.closed().is_empty() && s.text(&open.id, 0) == Some(big));
    put(&s, &e1, "secreto");
    s.clear().unwrap();
    assert!(!everything(&d.0).contains("secreto") && s.get(&open.id).is_some() && d.0.join("nota.txt").exists());
}
#[test]
fn heavy_panes_are_saved_less_often() {
    assert_eq!([0, 1000, 500_000, 1_000_000, snapshot::MAX_BYTES].map(|n| wait_before_save(n).as_secs()), [10, 10, 10, 20, 83]);
}
#[test]
fn dates_in_spanish() {
    // Mediodía local de hoy, para no depender de la zona horaria.
    let mut t = 1_798_300_000i64;
    while time_label(t) != "12:00" {
        t += 60 - t % 60
    }
    assert_eq!(day_label(t - 11 * 3600, t), "Hoy");
    assert_eq!(day_label(t - 13 * 3600, t), "Ayer");
    let old = day_label(t - 400 * 86_400, t);
    assert!(day_label(t - 3 * 86_400, t).split(' ').count() == 3 && old.split(' ').count() == 4, "{old}");
    assert!(note(t).starts_with("Sesión anterior · ") && note(t).ends_with(", 12:00"));
}
#[test]
fn pinned_tabs_remember_their_history() {
    let d = Dir::new();
    let p = d.0.join("tabs");
    let t = SavedTab { name: Some("api".into()), color: Some(TabColor::Red), directory: Some("/x".into()), history: Some("1a-2".into()), ..Default::default() };
    save(&p, &[t.clone()]).unwrap();
    assert_eq!(load(&p), [t]);
    fs::write(&p, "red\tapi\t/x\n\tb\t/y\t../z\n\tc\t/z\t1\t2\n").unwrap();
    assert_eq!(load(&p).iter().map(|t| (t.name.as_deref(), t.history.as_deref())).collect::<Vec<_>>(), [(Some("api"), None), (Some("b"), None)]);
}
#[test]
fn settings_and_actions() {
    let c = Config::default();
    assert_eq!((c.tab_history, c.tab_history_days, c.tab_history_size), (true, 30, 500));
    let c = Config::parse("tab-history = false\ntab-history-days = 365\ntab-history-size = 10\nkeybind = f5=reopen_tab\nkeybind = f6=reopen_session\nkeybind = f7=show_history");
    assert!(c.errors.is_empty() && !c.tab_history && (c.tab_history_days, c.tab_history_size) == (365, 10), "{:?}", c.errors);
    assert_eq!(Config::parse("tab-history = quizá\ntab-history-days = 0\ntab-history-size = 5").errors.len(), 3);
    let keys = Config::default().keybinds;
    let (a, b) = if cfg!(target_os = "macos") { ("cmd+shift+t", "cmd+y") } else { ("ctrl+shift+z", "ctrl+shift+h") };
    assert_eq!([a, b].map(|k| keys.get(&KeyTrigger::parse(k).unwrap()).map(String::as_str)), [Some("reopen_tab"), Some("show_history")]);
}
#[test]
fn history_remembers_the_group() {
    let d = Dir::new();
    let s = Store::open(&d.0).unwrap();
    let e = one(&s, Some(5), "g", 0);
    put(&s, &e, "x");
    assert_eq!(s.get(&e.id).unwrap().tab_group.as_deref(), Some("Wag\tgi"));
    // Guardada por una versión anterior.
    let info = fs::read_dir(d.0.join(&e.id)).unwrap().flatten().map(|f| f.path()).find(|p| fs::read_to_string(p).is_ok_and(|t| t.contains("tab_group"))).unwrap();
    let old: String = fs::read_to_string(&info).unwrap().lines().filter(|l| !l.starts_with("tab_group")).map(|l| format!("{l}\n")).collect();
    fs::write(&info, old).unwrap();
    assert_eq!(s.get(&e.id), Some(Entry { tab_group: None, ..e }));
}
#[test]
fn dates_in_english() {
    // El 21 de diciembre de 2026 y el de 2020 fueron lunes; mediodía local.
    let noon = |year: i32| unsafe {
        let mut d: libc::tm = std::mem::zeroed();
        (d.tm_year, d.tm_mon, d.tm_mday, d.tm_hour, d.tm_isdst) = (year - 1900, 11, 21, 12, -1);
        libc::mktime(&mut d) as i64
    };
    let (old, day) = (noon(2020), noon(2026));
    assert_eq!([day_label(day, day + 5 * 86_400), day_label(old, day)], ["lunes 21 dic", "lunes 21 dic 2020"]);
    assert_eq!(note(day), "Sesión anterior · 21 dic 2026, 12:00");
    crate::lang::with(crate::lang::Lang::En, || {
        assert_eq!([day_label(day, day), day_label(day - 86_400, day)], ["Today", "Yesterday"]);
        assert_eq!([day_label(day, day + 5 * 86_400), day_label(old, day)], ["Monday, Dec 21", "Monday, Dec 21, 2020"]);
        assert_eq!(note(day), "Previous session · Dec 21, 2026, 12:00");
    })
}
