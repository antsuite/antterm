use super::pty::{Exit, Harness};
use crate::snapshot::*;
use crate::*;
use std::sync::mpsc::channel;
use std::sync::Mutex;

fn term(c: usize, r: usize, s: &str) -> Terminal {
    let mut t = Terminal::new(c, r, 20_000);
    t.feed(s.as_bytes());
    t
}
fn all(t: &Terminal) -> Vec<Cell> {
    let cells = (t.first_abs()..t.first_abs() + t.total_lines()).flat_map(|i| t.line(i).unwrap().cells.clone());
    // El hueco y el espacio se ven igual.
    cells.map(|c| Cell { cp: if c.cp == 0 { 32 } else { c.cp }, ..c }).collect()
}
/// Líneas lógicas.
fn text(t: &Terminal) -> String {
    plain(&t.snapshot(MAX_LINES, MAX_BYTES))
}
const RICH: &str = "normal \x1b[1;31mrojo\x1b[0;2;3mtenue\x1b[0m\r\n\x1b[38;2;1;2;3;48;5;200mdirecto\x1b[0m \x1b[4:3;58;5;9mondas\x1b[0m \x1b[9;53;7mvarios\x1b[0m\r\n\
\x1b]8;;https://a.b/c?d=1;2\x1b\\enlace\x1b]8;;\x1b\\ ñandú 漢字 👩‍💻 e\u{301}\r\n\r\n   sangría\r\n\x1b[44mfondo hasta el final\x1b[K\x1b[0m\r\n";

#[test]
fn round_trip_keeps_text_and_looks() {
    let long = "0123456789漢".repeat(30);
    let a = term(80, 24, &format!("{RICH}{long}\r\n{}\r\nfin", "x".repeat(80)));
    let s = a.snapshot(MAX_LINES, MAX_BYTES);
    let mut b = Terminal::new(80, 24, 20_000);
    b.restore(&s, "");
    assert_eq!(all(&b), all(&a));
    assert_eq!(b.link(b.line(2).unwrap().cells[0].link), Some("https://a.b/c?d=1;2"));
    assert_eq!(b.snapshot(MAX_LINES, MAX_BYTES), s);
    // A otro ancho, las mismas líneas lógicas.
    let mut c = Terminal::new(37, 10, 20_000);
    c.restore(&s, "");
    assert_eq!(text(&c).lines().map(str::trim_end).collect::<Vec<_>>(), text(&a).lines().map(str::trim_end).collect::<Vec<_>>());
}
#[test]
fn note_goes_below_and_the_shell_continues_after_it() {
    let mut t = Terminal::new(40, 6, 100);
    t.restore("\x1b[31muno\x1b[0m\r\ndos", "Sesión\x1b[5m anterior\r\n");
    assert_eq!(t.screen_text().trim_end(), "uno\ndos\n── Sesión[5m anterior ──");
    assert_eq!((t.cursor_x(), t.cursor_y()), (0, 3));
    t.feed(b"$ ");
    assert_eq!(t.lines[3].cells[0].flags, 0);
}
#[test]
fn keeps_the_latest_whole_lines() {
    let t = term(20, 3, "uno\r\ndos\r\ntres\r\ncuatro\r\ncinco");
    assert_eq!(plain(&t.snapshot(2, MAX_BYTES)), "cuatro\ncinco\n");
    assert_eq!(plain(&t.snapshot(MAX_LINES, 16)), "cuatro\ncinco\n");
    assert_eq!(t.snapshot(MAX_LINES, 3), "");
    assert_eq!(Terminal::new(20, 3, 10).snapshot(MAX_LINES, MAX_BYTES), "");
}
#[test]
fn saves_what_is_under_a_full_screen_program() {
    let mut t = term(20, 3, "a\r\nb\r\nc\r\ndebajo\x1b[?1049h\x1b[2J\x1b[Hen vim");
    assert_eq!(text(&t), "a\nb\nc\ndebajo\n");
    t.resize(10, 5);
    assert_eq!(text(&t), "a\nb\nc\ndebajo\n");
}
#[test]
fn cleared_text_is_gone() {
    let mut t = term(20, 3, "secreto\r\n1\r\n2\r\n3\r\n4");
    for clear in [|t: &mut Terminal| t.clear_all(), |t: &mut Terminal| t.feed(b"\x1b[H\x1b[2J\x1b[3J"), |t: &mut Terminal| t.full_reset()] {
        t.feed(b"secreto\r\n1\r\n2\r\n3\r\n4");
        let n = t.changes();
        clear(&mut t);
        assert!(t.changes() > n && !text(&t).contains("secreto"));
    }
}
#[test]
fn a_tampered_file_only_brings_text_and_colors() {
    let hostile = "a\x1b]52;c;SG9sYQ==\x07b\x1b[c\x1b[6n\x1b[?1049h\x1b[?1000h\x1b[?2004h\x1b]0;título\x1b\\c\x1b[3;5r\x1b[2J\x1b(0\x1bc\x1bP$qm\x1b\\\x1b]133;A;k=x\x07\x07\x08\x0e\u{9b}5nd\x1b[>1u\x1b[?25l\x1b[31m\x1b[";
    for cut in 0..=hostile.len() {
        let Some(h) = hostile.get(..cut) else { continue };
        let mut t = Terminal::new(30, 5, 100);
        t.restore(h, "n");
        t.feed(b"z");
        assert!(t.take_events().is_empty() && t.take_responses().is_empty() && !t.is_alt(), "{h:?}");
        assert_eq!((format!("{:?}", t.modes()), t.title()), (format!("{:?}", Terminal::new(30, 5, 100).modes()), ""));
        assert!((t.top, t.bottom, t.kitty_flags()) == (0, 4, 0) && t.lines[t.cur.y].cells[0].fg == 0 && t.row_text(t.cur.y) == "z");
        runs(h, t.colors(), 10);
    }
    assert_eq!(plain(hostile), "abc5nd");
}
#[test]
fn preview_has_resolved_colors() {
    let c = ColorScheme { foreground: 0xEEEEEE, background: 0x111111, ..Default::default() };
    let a = term(20, 5, "viejo\r\n\x1b[31mrojo\x1b[7mx\x1b[0m\r\nfin");
    let r = runs(&a.snapshot(MAX_LINES, MAX_BYTES), &c, 2);
    let run = |t: &str, fg, bg, flags| Run { text: t.into(), fg, bg, flags };
    assert_eq!(r, [run("rojo", 0xCD0000, None, 0), run("x", 0x111111, Some(0xCD0000), crate::cell::INVERSE), run("\nfin", 0xEEEEEE, None, 0)]);
}
#[test]
fn an_empty_prompt_is_not_saved_but_typed_text_is() {
    let mut t = Terminal::new(40, 10, 100);
    t.enable_cards("k".into());
    t.set_cards_visible(true);
    t.feed(b"\x1b]133;A;k=k\x07$ \x1b]133;B;k=k\x07");
    t.feed(b"ls\r\n");
    t.feed(b"\x1b]133;C;k=k\x07salida\r\n\x1b]133;D;0;k=k\x07\x1b]133;A;k=k\x07$ \x1b]133;B;k=k\x07");
    assert_eq!(text(&t), "$ ls\nsalida\n");
    t.feed(b"a medias");
    assert_eq!(text(&t), "$ ls\nsalida\n$ a medias\n");
}
#[test]
fn a_real_shell_starts_below() {
    let (tx, exit) = channel();
    let cmd = ["/bin/sh", "-c", "read x; echo \"leí $x\"; sleep 5"].map(String::from).to_vec();
    let o = SessionOptions { command: Some(cmd), restore: Some(("de \x1b[32mantes\x1b[0m\r\n".into(), "nota".into())), ..Default::default() };
    let h = Harness { s: Session::start(o, Exit(Mutex::new(tx)), |_| {}).unwrap(), exit };
    assert!(!h.s.used());
    h.write("hola");
    assert!(!h.s.used());
    h.write("\r");
    h.text("leí hola");
    assert!(h.s.used() && h.screen().starts_with("de antes\n── nota ──\n"));
}
/// Retiene el terminal mientras dura: tiene que ser breve. Se mide con `--release`.
#[test]
#[ignore]
fn snapshot_cost() {
    let t = term(100, 30, &format!("\x1b[32m{}\x1b[0m {}\r\n", "a".repeat(40), "b".repeat(58)).repeat(10_000));
    let s = std::time::Instant::now();
    let n = t.snapshot(MAX_LINES, MAX_BYTES).len();
    println!("{n} bytes en {:?}", s.elapsed());
}
