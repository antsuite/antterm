use super::cards::{marks, term};
use crate::notify::*;
use crate::*;
use std::time::{Duration, Instant};

fn end(command: Option<&str>, status: Option<i32>, seconds: u64) -> Finished {
    Finished { command: command.map(Into::into), directory: "/srv/web".into(), status, seconds }
}
/// Los avisos entre lo que emite el terminal.
fn asked_by(s: &str) -> Vec<(Option<String>, String)> {
    let mut t = Terminal::new(20, 3, 0);
    t.feed(s.as_bytes());
    t.take_events().into_iter().filter_map(|e| if let Event::Notify { title, body } = e { Some((title, body)) } else { None }).collect()
}

#[test]
fn a_long_command_says_how_it_went() {
    let say = |e: Finished, tab| finished(&e, tab, Some(10)).map(|n| (n.title, n.body, n.mark)).unwrap();
    assert_eq!(say(end(Some("npm test"), Some(0), 134), Some("web")), ("✓ npm test".into(), "Terminó · 2 min 14 s · web · /srv/web".into(), Mark::Done));
    assert_eq!(say(end(Some("cargo build"), Some(101), 48), None), ("✗ cargo build".into(), "Falló (101) · 48 s · /srv/web".into(), Mark::Failed));
    assert_eq!(say(end(None, None, 3900), None), ("✓ Comando".into(), "Terminó · 1 h 5 min · /srv/web".into(), Mark::Done));
    assert_eq!(say(end(Some("  \n for x\ndo y"), Some(0), 10), None).0, "✓ for x");
    let long = say(end(Some(&"ñ".repeat(200)), Some(0), 10), None).0;
    assert_eq!((long.chars().count(), long.ends_with('…')), (82, true));
    let home = Finished { directory: String::new(), ..end(Some("ls\u{1b}[31m"), Some(0), 10) };
    assert_eq!(say(home, None), ("✓ ls[31m".into(), "Terminó · 10 s".into(), Mark::Done));
}
#[test]
fn short_cancelled_or_disabled_commands_are_silent() {
    assert_eq!(finished(&end(Some("x"), Some(0), 9), None, Some(10)), None);
    assert_eq!(finished(&end(Some("x"), Some(130), 99), None, Some(10)), None);
    assert_eq!(finished(&end(Some("x"), Some(1), 99), None, None), None);
}
#[test]
fn the_shell_reports_the_end_once() {
    let ends = |t: &mut Terminal| t.take_events().into_iter().filter_map(|e| if let Event::Finished(f) = e { Some((f.command, f.status, f.seconds)) } else { None }).collect::<Vec<_>>();
    let mut t = term(30, 8, "<A>$ <B>make todo\r\n<C:make todo>hola\r\n");
    assert_eq!(ends(&mut t), []);
    t.feed(b"\x1b]133;D;k=otra;e=1\x1b\\");
    assert_eq!(ends(&mut t), []);
    marks(&mut t, "<D:2>");
    assert_eq!(ends(&mut t), [(Some("make todo".into()), Some(2), 0)]);
    // Repetida, o tras un prompt vacío.
    marks(&mut t, "<D:2><A>$ <B>\r\n<D:0><A>$ <B>");
    assert_eq!(ends(&mut t), []);
}
#[test]
fn programs_can_ask() {
    let one = |t: Option<&str>, b: &str| vec![(t.map(String::from), b.to_string())];
    assert_eq!(asked_by("\x1b]9;hola\x07"), one(None, "hola"));
    assert_eq!(asked_by("\x1b]9;13 pruebas; bien\x1b\\"), one(None, "13 pruebas; bien"));
    assert_eq!(asked_by("\x1b]777;notify;T;a;b\x07"), one(Some("T"), "a;b"));
    assert_eq!(asked_by("\x1b]777;notify;T;\x07"), one(Some("T"), ""));
    assert_eq!(asked_by("\x1b]777;notify;;b\x07"), one(None, "b"));
    // ConEmu, vacíos y lo que no es un aviso.
    for s in ["9;4;1;50", "9;4", "9;12", "9;", "9; ", "9", "777;otra;x", "777;notify;;", "777"] {
        assert_eq!(asked_by(&format!("\x1b]{s}\x07")), [], "{s}")
    }
    assert_eq!(asked_by(&format!("\x1b]9;{}\x07", "x".repeat(2 << 20))), []);
    let v = asked_by(&format!("\x1b]777;notify;{};a\u{202e}b\u{85}{}\x07", "t".repeat(300), "c".repeat(900)));
    assert_eq!((v[0].0.as_ref().unwrap().chars().count(), v[0].1.chars().count(), v[0].1.starts_with("abc")), (100, 500, true));
    assert_eq!(asked(None, "hola", "web"), Notice { title: "web".into(), body: "hola".into(), mark: Mark::Asked });
    assert_eq!(asked(Some("T"), "hola", "web").title, "T");
}
#[test]
fn requests_are_paced() {
    let (mut p, t) = (Pace::default(), Instant::now());
    let at = |s| t + Duration::from_secs(s);
    assert_eq!([p.hold(at(0)), p.hold(at(2)), p.hold(at(5)), p.hold(at(6))].map(|d| d.as_secs()), [0, 3, 0, 4]);
}
#[test]
fn a_flood_keeps_the_last_request_and_the_end() {
    let mut t = term(30, 8, "<A>$ <B>x\r\n<C:x>");
    (0..2000).for_each(|i| t.feed(format!("\x07\x1b]9;n{i}\x07").as_bytes()));
    marks(&mut t, "<D:1>");
    let e = t.take_events();
    assert!(e.len() < 300 && matches!(e.last(), Some(Event::Finished(f)) if f.status == Some(1)));
    assert!(matches!(e.iter().rev().find(|e| matches!(e, Event::Notify { .. })), Some(Event::Notify { body, .. }) if body == "n1999"));
}
#[test]
fn restored_text_never_asks() {
    let mut t = Terminal::new(20, 5, 10);
    t.restore("a\x1b]9;hola\x07b\x1b]777;notify;T;x\x1b\\c\x1b]133;D;e=0\x07", "nota");
    assert!(t.take_events().iter().all(|e| !matches!(e, Event::Notify { .. } | Event::Finished(_))));
}
#[test]
fn config_notifications() {
    let d = Config::default();
    assert_eq!((d.notify_after(), d.program_notifications), (Some(10), true));
    let c = Config::parse("command-notifications-after = 86400\nprogram-notifications = false");
    assert!(c.errors.is_empty() && c.notify_after() == Some(86_400) && !c.program_notifications);
    assert_eq!(Config::parse("command-notifications = false").notify_after(), None);
    assert_eq!(Config::parse("command-notifications-after = 0\ncommand-notifications-after = 86401\ncommand-notifications = 3").errors.len(), 3);
}
#[test]
fn messages_follow_the_language() {
    crate::lang::with(crate::lang::Lang::En, || {
        let say = |e: Finished| finished(&e, None, Some(10)).map(|n| (n.title, n.body)).unwrap();
        assert_eq!(say(end(Some("make"), Some(101), 48)), ("✗ make".into(), "Failed (101) · 48 s · /srv/web".into()));
        assert_eq!(say(end(None, None, 60)), ("✓ Command".into(), "Finished · 1 min 0 s · /srv/web".into()));
        assert_eq!([Mark::Done, Mark::Failed, Mark::Asked].map(Mark::label), ["finished", "failed", "notice"]);
    })
}
