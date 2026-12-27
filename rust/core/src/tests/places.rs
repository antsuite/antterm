use super::cards::{find, last, marks, term, term_sb};
use crate::places::errors;
use crate::*;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Carpeta propia con un repositorio y archivos; se borra al soltarla.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().canonicalize().unwrap().join(format!("ant-rutas-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join(".git")).unwrap();
        Dir(d)
    }
    fn file(&self, p: &str) -> &Dir {
        let f = self.0.join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, "x").unwrap();
        self
    }
    fn path(&self, p: &str) -> String {
        self.0.join(p).to_string_lossy().into()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// Lo que se reconoce sobre `under` en un texto: rutas, línea y columna.
fn at(text: &str, under: &str) -> Option<(Vec<String>, Option<usize>, Option<usize>)> {
    let mut t = Terminal::new(200, 10, 100);
    t.feed(text.replace('\n', "\r\n").as_bytes());
    let y = find(&t, under);
    let row: Vec<char> = t.line(y).unwrap().text().chars().collect();
    let u: Vec<char> = under.chars().collect();
    let x = row.windows(u.len()).position(|w| w == u).unwrap();
    t.place_at(GridPoint::new(y, x)).map(|p| (p.paths, p.line, p.column))
}
fn first(text: &str, under: &str) -> Option<(String, Option<usize>, Option<usize>)> {
    at(text, under).map(|p| (p.0[0].clone(), p.1, p.2))
}
fn is(p: &str, line: usize, column: usize) -> Option<(String, Option<usize>, Option<usize>)> {
    Some((p.into(), Some(line), Some(column).filter(|c| *c > 0)))
}

#[test]
fn every_tool_writes_paths_its_way() {
    assert_eq!(first("  --> src/main.rs:12:5", "main"), is("src/main.rs", 12, 5));
    assert_eq!(first("thread 'x' panicked at src/lib.rs:8:3:", "lib"), is("src/lib.rs", 8, 3));
    assert_eq!(first("./main.go:12:3: undefined: x", "main"), is("./main.go", 12, 3));
    assert_eq!(first("src/a.c:7:2: error: falta ;", "a.c"), is("src/a.c", 7, 2));
    assert_eq!(first("src/app.ts(42,7): error TS2322: no", "app"), is("src/app.ts", 42, 7));
    assert_eq!(first("src/app.ts:42:7 - error TS2322", "42"), is("src/app.ts", 42, 7));
    assert_eq!(first("  File \"app/uno.py\", line 42, in <module>", "uno"), is("app/uno.py", 42, 0));
    assert_eq!(first("tests/test_a.py:12: AssertionError", "test_a"), is("tests/test_a.py", 12, 0));
    assert_eq!(first("FAILED tests/test_a.py::test_x - no", "test_a"), Some(("tests/test_a.py".into(), None, None)));
    assert_eq!(first("    at Object.<anonymous> (/x/app.js:42:7)", "app"), is("/x/app.js", 42, 7));
    assert_eq!(first("    at file:///x/mi%20app.js:42:7", "app"), is("/x/mi app.js", 42, 7));
    assert_eq!(first(" ❯ src/a.test.ts:3:4", "a.test"), is("src/a.test.ts", 3, 4));
    assert_eq!(first("src/a.rs:12:let x = 1", "a.rs"), is("src/a.rs", 12, 0));
    assert_eq!(first("PHP Fatal error: no in /x/a.php on line 12", "a.php"), is("/x/a.php", 12, 0));
    assert_eq!(first("[ERROR] /x/Foo.java:[12,5] no", "Foo"), is("/x/Foo.java", 12, 5));
    assert_eq!(first("(mira src/camión.ts:3.)", "cami"), is("src/camión.ts", 3, 0));
    assert_eq!(first("\tmodified:   src/a.ts", "a.ts"), Some(("src/a.ts".into(), None, None)));
}
#[test]
fn eslint_puts_the_path_above() {
    let s = "/x/uno.ts\n   1:2  error  no\n  42:7  warning  tampoco\n\n/x/dos.ts\n  3:4  error  no\n\n✖ 3 problems";
    assert_eq!(first(s, "42:7"), is("/x/uno.ts", 42, 7));
    assert_eq!(first(s, "3:4"), is("/x/dos.ts", 3, 4));
    assert_eq!(first("hola\n\n  42:7  error", "42:7"), None);
    assert_eq!(first("dice algo: a.b\n  42:7  error", "42:7"), None);
}
#[test]
fn not_everything_is_a_path() {
    for (s, on) in [("a las 12:30:45 ya", "30"), ("el 42:7 no", "42"), ("https://a.com/b.js:3:4", "b.js"), ("... ---", "--"), ("100%", "100")] {
        assert_eq!(first(s, on), None, "{s}")
    }
    // Parecen rutas, pero no hay archivo: lo dice `resolve`.
    let p = |s: &str| FilePlace { paths: vec![s.into()], line: Some(1), column: None, span: SearchMatch { start: GridPoint::new(0, 0), end: GridPoint::new(0, 0) }, directory: Some("/".into()) };
    assert_eq!((p("localhost").resolve(None), p("127.0.0.1").resolve(None), p("tmp").resolve(None), p("/dev/null").resolve(None)), (None, None, None, None));
}
#[test]
fn other_readings_come_after() {
    assert_eq!(at("+++ b/src/a.ts", "a.ts").unwrap().0, ["b/src/a.ts", "src/a.ts"]);
    assert_eq!(at("--config=src/a.json", "a.json").unwrap().0, ["--config=src/a.json", "src/a.json"]);
    let spaced = at("abre \"mi carpeta/a.py\", line 3", "a.py").unwrap();
    assert_eq!((spaced.0[0].as_str(), spaced.1), ("mi carpeta/a.py", Some(3)));
}
#[test]
fn a_path_cut_by_the_width_is_whole() {
    let mut t = Terminal::new(12, 10, 100);
    t.feed(b"en src/largo/archivo.ts:42:7 no");
    for y in 0..3 {
        let p = t.place_at(GridPoint::new(y, 3)).unwrap();
        assert_eq!((p.paths[0].as_str(), p.line, p.column), ("src/largo/archivo.ts", Some(42), Some(7)));
        assert_eq!((p.span.start, p.span.end), (GridPoint::new(0, 3), GridPoint::new(2, 3)));
    }
    assert!(t.place_at(GridPoint::new(2, 4)).is_none() && t.place_at(GridPoint::new(99, 0)).is_none());
}
#[test]
fn links_to_files_count() {
    let mut t = Terminal::new(40, 4, 10);
    t.feed(b"ver \x1b]8;;file:///x/a.rs:3:4\x1b\\aqui\x1b]8;;\x1b\\ ya");
    let p = t.place_at(GridPoint::new(0, 5)).unwrap();
    assert_eq!((p.paths[0].as_str(), p.line, p.span.start.col, p.span.end.col), ("/x/a.rs", Some(3), 4, 7));
}
#[test]
fn found_from_the_folder_up_to_the_repository() {
    let d = Dir::new("subir");
    d.file("src/a.ts").file("web/src/a.ts").file("web/b.ts").file("raro -x $(y).ts");
    let p = |s: &str, dir: Option<String>| FilePlace { paths: vec![s.into()], line: Some(1), column: None, span: SearchMatch { start: GridPoint::new(0, 0), end: GridPoint::new(0, 0) }, directory: dir };
    let file = |s: &str, dir: &str| p(s, Some(d.path(dir))).resolve(None).map(|f| f.to_string_lossy().into_owned());
    assert_eq!(file("src/a.ts", "web"), Some(d.path("web/src/a.ts")));
    assert_eq!(file("src/a.ts", "web/src"), Some(d.path("web/src/a.ts")));
    assert_eq!(file("web/b.ts", "web/src"), Some(d.path("web/b.ts")));
    assert_eq!(file("./../src/a.ts", "web"), Some(d.path("src/a.ts")));
    assert_eq!(file("raro -x $(y).ts", ""), Some(d.path("raro -x $(y).ts")));
    assert_eq!((file("src", ""), file("no.ts", ""), file("", "")), (None, None, None));
    // Sin la del comando, la del panel; sin ninguna, solo las absolutas.
    assert!(p("src/a.ts", None).resolve(Some(&d.path(""))).is_some());
    assert!(p("src/a.ts", None).resolve(None).is_none() && p(&d.path("src/a.ts"), None).resolve(None).is_some());
    // Fuera de un repositorio no se sube.
    fs::remove_dir(d.0.join(".git")).unwrap();
    assert_eq!(file("web/b.ts", "web/src"), None);
}
#[test]
fn errors_of_a_card() {
    let d = Dir::new("tarjeta");
    d.file("src/a.ts").file("src/b.ts").file("node_modules/x/i.js");
    let run = |cmd: &str, out: &str, status: i32| {
        let s = format!("\x1b]7;file://{}\x07<A>$ <B>{cmd}\r\n<C:{cmd}>{}\r\n<D:{status}><A>$ <B>", d.path(""), out.replace('\n', "\r\n"));
        term(80, 30, &s)
    };
    let mut t = run("tsc", "src/a.ts:1:2 no\nsrc/a.ts:1:9 otra\nsrc/no.ts:3:4\n(node_modules/x/i.js:5:6)\nsrc/b.ts\nsrc/b.ts(7,8): no", 1);
    let id = t.cards().find(|c| c.state == CardState::Done).unwrap().id;
    let v = t.card_places(id);
    assert_eq!(v.iter().map(|p| p.line.unwrap()).collect::<Vec<_>>(), [1, 1, 3, 5, 7]);
    let e = errors(&v, None);
    assert_eq!(e.iter().map(|e| (e.0, e.1.to_string_lossy().into_owned())).collect::<Vec<_>>(), [(0, d.path("src/a.ts")), (4, d.path("src/b.ts"))]);
    // La cuenta llega después y se ve en la cabecera, si cabe.
    let failed = t.take_failed();
    assert!(failed.len() == 1 && failed[0].0 == id && t.take_failed().is_empty());
    let head = |t: &Terminal, buttons| t.card_header(id, buttons, Instant::now()).unwrap().cells.iter().map(|c| c.text()).collect::<String>();
    assert!(t.error_card(None).is_none() && t.error_card(Some(id)) == Some(id));
    assert!(t.set_errors(id, 2) && !t.set_errors(id, 2));
    assert!(head(&t, false).contains("Error 1 · 2 ubicaciones"), "{}", head(&t, false));
    assert!(t.card_summary(id).unwrap().contains("2 ubicaciones") && t.error_card(None) == Some(id));
    t.resize(30, 30);
    assert!(head(&t, false).contains("Error 1") && !head(&t, false).contains("ubic"));
    // Sin fallo no se mira; con ssh, nada.
    assert!(run("grep", "src/a.ts:1:2", 0).take_failed().is_empty());
    let mut t = run("ssh casa", "src/a.ts:1:2", 1);
    let y = find(&t, "src/a.ts");
    assert!(t.take_failed().is_empty() && t.place_at(GridPoint::new(y, 3)).is_none());
}
#[test]
fn many_lines_do_not_stall() {
    let body = "error en src/archivo.ts:12:5 \"con comillas\" y (más) texto: 12:30:45\r\n".repeat(10_000);
    let mut t = term_sb(100, 30, 20_000, "<A>$ <B>x\r\n<C:x>");
    t.feed(body.as_bytes());
    let start = Instant::now();
    marks(&mut t, "<D:1>");
    let v = t.take_failed();
    assert_eq!(v[0].1.len(), 2000);
    let id = last(&t).id;
    assert!(t.error_card(Some(id)).is_some());
    // Una sola línea enorme llena de comillas.
    let mut t = Terminal::new(100, 30, 5000);
    t.feed("\"a b.c ".repeat(20_000).as_bytes());
    let _ = t.place_at(GridPoint::new(t.first_abs() + t.total_lines() - 2, 3));
    // Tarda décimas; el margen es para equipos lentos y cargados.
    assert!(start.elapsed() < Duration::from_secs(8), "{:?}", start.elapsed())
}

// --- Editor

#[test]
fn each_editor_gets_its_line() {
    use crate::editor::{is_valid, plan};
    let d = Dir::new("editor");
    let own = |name: &str| {
        d.file(name);
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(d.0.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        d.path(name)
    };
    let args = |setting: &str, line, col| plan(setting, "/x/-r $(a).ts", line, col).map(|(v, t)| (v[1..].join("|"), t));
    let ok = |s: &str, t| Ok((s.to_string(), t));
    assert_eq!(args(&own("code"), Some(42), Some(7)), ok("--goto|/x/-r $(a).ts:42:7", false));
    assert_eq!(args(&own("code"), None, None), ok("/x/-r $(a).ts", false));
    assert_eq!(args(&own("zed"), Some(42), None), ok("/x/-r $(a).ts:42:1", false));
    assert_eq!(args(&own("webstorm"), Some(42), Some(7)), ok("--line|42|--column|7|/x/-r $(a).ts", false));
    assert_eq!(args(&own("nvim"), Some(42), Some(7)), ok("+call cursor(42,7)|/x/-r $(a).ts", true));
    let other = own("mi-editor");
    assert_eq!(args(&format!("{other} -l {{line}} '-c {{column}}' {{file}}"), Some(42), None), ok("-l|42|-c 1|/x/-r $(a).ts", false));
    assert_eq!(plan(&format!("{other} {{file}}"), "/x/{line}", Some(3), None).unwrap().0[1], "/x/{line}");
    assert!(plan("webstorm", "/x", None, None).is_err_and(|e| e.contains("webstorm")) || cfg!(target_os = "macos"));
    assert!(plan("/no/hay/code", "/x", None, None).is_err());
    for (s, good) in [("auto", true), ("code", true), ("/a/b/nvim", true), ("raro", false), ("raro {file}", true), ("raro 'x {file}", false), ("raro x", false), ("{file} x", false), ("", false)] {
        assert_eq!(is_valid(s), good, "{s}")
    }
    let c = Config::parse("editor = raro");
    assert!(c.editor == "auto" && c.errors.len() == 1 && Config::parse("editor = zed").editor == "zed" && Config::parse("editor = zed\neditor =").editor == "auto");
}
#[test]
fn the_editor_runs_without_a_shell() {
    use crate::editor::open;
    use std::os::unix::fs::PermissionsExt;
    let d = Dir::new("lanzar");
    let script = |name: &str, body: &str| {
        fs::write(d.0.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(d.0.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        d.path(name)
    };
    let good = script("anota", &format!("printf '%s\\n' \"$@\" > '{}'", d.path("salida")));
    assert_eq!(open(&format!("{good} {{file}} {{line}}"), "/x/a b;touch y", Some(3), None), Ok(None));
    assert_eq!(fs::read_to_string(d.0.join("salida")).unwrap(), "/x/a b;touch y\n3\n");
    let env = script("entorno", &format!("env > '{}'", d.path("variables")));
    assert_eq!(open(&format!("{env} {{file}}"), "/x", None, None), Ok(None));
    assert!(!fs::read_to_string(d.0.join("variables")).unwrap().contains("ANTTERM_LANGUAGE"));
    let bad = script("falla", "exit 3");
    assert!(open(&format!("{bad} {{file}}"), "/x", None, None).is_err_and(|e| e.contains("falla")));
    let vim = script("vim", "");
    let v = open(&vim, "/x", Some(2), None).unwrap().unwrap();
    assert!(v[0] == "/usr/bin/env" && v[1].starts_with("PATH=/") && v[2..] == [vim, "+call cursor(2,1)".into(), "/x".into()]);
}
#[test]
fn error_keys() {
    let c = Config::default();
    let key = |s: &str| c.keybinds.get(&KeyTrigger::parse(s).unwrap()).map(String::as_str);
    let (next, previous) = if cfg!(target_os = "macos") { ("cmd+e", "cmd+shift+e") } else { ("ctrl+shift+j", "ctrl+alt+j") };
    assert_eq!((key(next), key(previous)), (Some("next_error"), Some("previous_error")));
}

// --- Lo que encontró la revisión

#[test]
fn accents_in_two_parts_are_kept() {
    assert_eq!(first("src/camio\u{301}n.ts:3:4", "src"), is("src/camio\u{301}n.ts", 3, 4));
}
#[test]
fn ssh_behind_other_commands() {
    let path = |cmd: &str| {
        let t = term(80, 10, &format!("<A>$ <B>{cmd}\r\n<C:{cmd}>src/a.ts:1:2\r\n<D:1><A>$ <B>"));
        let y = find(&t, "src/a.ts");
        t.place_at(GridPoint::new(y, 3)).is_some()
    };
    for s in ["TERM=xterm ssh casa", "sudo ssh casa", "sudo -u ana ssh casa", "slogin casa", "sshpass -p x ssh casa", "cd x && ssh casa", "/usr/bin/ssh casa", "env A=1 mosh casa"] {
        assert!(!path(s), "{s}")
    }
    for s in ["make", "cat ssh", "A=1 make ssh", "sudo make", "git log"] {
        assert!(path(s), "{s}")
    }
}
#[test]
fn quoted_path_with_its_position_inside() {
    for on in ["mi", "a.ts"] {
        let p = at("ver \"mi carpeta/a.ts:42:7\" ya", on).unwrap();
        assert_eq!((p.0[0].as_str(), p.1, p.2), ("mi carpeta/a.ts", Some(42), Some(7)))
    }
    assert_eq!(at("\"falla en src/a.ts:42:7\"", "a.ts").map(|p| (p.0.contains(&"src/a.ts".into()), p.1)), Some((true, Some(42))));
}
#[test]
fn the_go_library_is_skipped_but_not_your_code() {
    let d = Dir::new("go");
    d.file("sdk/src/runtime/proc.go").file("sdk/src/net/http/server.go").file("go/src/miapp/main.go");
    let p = |s: &str| FilePlace { paths: vec![d.path(s)], line: Some(1), column: None, span: SearchMatch { start: GridPoint::new(0, 0), end: GridPoint::new(0, 0) }, directory: None };
    let e = errors(&[p("sdk/src/net/http/server.go"), p("go/src/miapp/main.go")], None);
    assert_eq!(e.iter().map(|e| e.0).collect::<Vec<_>>(), [1]);
}
#[test]
fn a_running_command_that_cleared_the_screen() {
    let mut t = term(80, 10, "<A>$ <B>uno\r\n<C:uno>x\r\n<D:0><A>$ <B>tsc -w\r\n<C:tsc -w>\x1b[3J\x1b[H\x1b[2Jsrc/a.ts:1:2 no\r\n");
    let c = last(&t);
    let id = c.id;
    assert_eq!(t.card_places(id).len(), 1);
    assert_eq!((t.step_card(None, -1), t.error_card(t.step_card(None, -1))), (Some(id), Some(id)));
    marks(&mut t, "\x1b[H\x1b[2Jsrc/b.ts:3:4 no\r\n");
    assert_eq!(t.card_places(id).iter().map(|p| p.line).collect::<Vec<_>>(), [Some(3)]);
}
