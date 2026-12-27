use crate::catalog::{foreign, parse, render, Entries, Vars, SOURCES};
use crate::lang::Lang;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn entries(s: &str) -> Entries {
    parse(s).unwrap()
}
fn es(source: &str, key: &str, vars: &Vars) -> String {
    render(Lang::Es, &entries(source), &Entries::new(), key, vars)
}

#[test]
fn parses_entries() {
    let e = entries("# nota\n\n a.b = x = y \nc = uno\\ndos\n");
    assert_eq!((e.len(), e["a.b"].as_str(), e["c"].as_str()), (2, "x = y", "uno\ndos"));
    for (bad, line) in [("a = 1\na = 2", "2"), ("a = ", "1"), ("a =", "1"), ("x\n", "1"), ("a = 1\n\nb=2", "3")] {
        assert!(parse(bad).unwrap_err().contains(&format!("línea {line}")), "{bad}")
    }
}
#[test]
fn fills_by_name() {
    assert_eq!(es("k = {b} y {a}", "k", &[("a", &1), ("b", &"dos")]), "dos y 1");
    assert_eq!(es("k = usa {{file}}", "k", &[]), "usa {file}");
    // Una rama o una ruta pueden llevar llaves.
    assert_eq!(es("k = «{a}» {b}", "k", &[("a", &"{b}{{"), ("b", &"}")]), "«{b}{{» }");
    assert_eq!(es("k = {otra} {", "k", &[("a", &1)]), "{otra} {");
}
#[test]
fn picks_plural() {
    let e = entries("k.one = una\nk.other = {n} cosas");
    for l in Lang::ALL {
        assert_eq!([0, 1, 2].map(|n| render(l, &e, &e, "k", &[("n", &n)])), ["0 cosas", "una", "2 cosas"])
    }
}
#[test]
fn falls_back() {
    let (es, en) = (entries("a = hola"), entries("a = hello\nb = {x} only"));
    let get = |k| render(Lang::Es, &es, &en, k, &[("x", &"English")]);
    assert_eq!([get("a"), get("b"), get("no.existe")], ["hola", "English only", "no.existe"]);
}

fn variables(text: &str) -> BTreeSet<String> {
    let t = text.replace("{{", "").replace("}}", "");
    t.split('{').skip(1).map(|s| s.split_once('}').expect(text).0.to_string()).collect()
}
#[test]
fn languages_match() {
    let all = SOURCES.map(entries);
    let keys = |e: &Entries| e.keys().cloned().collect::<BTreeSet<_>>();
    assert_eq!(keys(&all[0]), keys(&all[1]));
    for (k, text) in &all[0] {
        let mut v = [variables(text), variables(&all[1][k])];
        if let Some(base) = k.strip_suffix(".one") {
            assert!(all[0].contains_key(&format!("{base}.other")), "{k}");
            v.iter_mut().for_each(|v| v.retain(|x| x != "n"))
        } else if let Some(base) = k.strip_suffix(".other") {
            assert!(all[0].contains_key(&format!("{base}.one")) && v.iter().all(|v| v.contains("n")), "{k}")
        }
        assert_eq!(v[0], v[1], "{k}")
    }
}

/// Lo que quede en español en `en.txt` no lo ven las demás pruebas, que aprenden de ahí las palabras inglesas.
#[test]
fn english_is_translated() {
    let all = SOURCES.map(entries);
    for (k, text) in &all[1] {
        assert!(!text.contains(|c| "áéíóúñ¿¡«»".contains(c)), "{k}: {text}");
        let words = text.split(['{', '}']).step_by(2).any(|s| s.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 3));
        let same = ["git.rebase", "tabs.color", "cards.error", "terminal.label"].contains(&k.as_str());
        assert!(!words || same || *text != all[0][k], "sin traducir: {k} = {text}")
    }
}

/// Las claves que pide un archivo con `call`, que es `t!(` o `tr(`.
fn used(path: &Path, call: &str, out: &mut BTreeSet<String>) {
    let source = std::fs::read_to_string(path).unwrap();
    let code: String = source.lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| l.to_owned() + "\n").collect();
    for (i, _) in code.match_indices(call) {
        let before = &code[..i];
        if before.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') || before.ends_with("func ") {
            continue;
        }
        let rest = code[i + call.len()..].trim_start();
        let key = rest.strip_prefix('"').and_then(|r| r.split_once('"')).unwrap_or_else(|| panic!("{}: la clave no es un literal: {:.60}", path.display(), rest)).0;
        out.insert(key.into());
    }
}
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).map(|e| e.unwrap().path()) {
        let name = e.file_name().unwrap().to_string_lossy().into_owned();
        if e.is_dir() {
            if name != "tests" { sources(&e, out) }
        } else if name.ends_with(".rs") || name.ends_with(".swift") {
            out.push(e)
        }
    }
}
#[test]
fn code_and_catalog_match() {
    let root = std::env::var("ANT_ROOT").ok().map(PathBuf::from);
    let dirs = match &root {
        Some(r) => ["rust/core/src", "rust/ffi/src", "rust/linux/src", "Sources"].map(|d| r.join(d)).to_vec(),
        None => vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")],
    };
    let (mut files, mut keys) = (Vec::new(), BTreeSet::new());
    dirs.iter().for_each(|d| sources(d, &mut files));
    files.iter().for_each(|f| used(f, if f.extension().unwrap() == "rs" { "t!(" } else { "tr(" }, &mut keys));
    let have: BTreeSet<String> = entries(SOURCES[0]).into_keys().map(|k| k.trim_end_matches(".one").trim_end_matches(".other").into()).collect();
    let missing: Vec<_> = keys.difference(&have).collect();
    assert!(missing.is_empty(), "no están en el catálogo: {missing:?}");
    if root.is_some() {
        let unused: Vec<_> = have.difference(&keys).collect();
        assert!(unused.is_empty(), "nadie las usa: {unused:?}")
    }
}
#[test]
fn finds_loose_texts() {
    assert!(["Ver", "Panel Git", "Cerrar", "¿Y?"].iter().all(|s| is_spanish(s)) && !["View", "PR", "Rebase", "Git panel"].iter().any(|s| is_spanish(s)))
}
#[test]
fn finds_foreign_words() {
    assert_eq!(foreign("Cerrar pestaña", Lang::En).as_deref(), Some("cerrar"));
    assert_eq!(foreign("Close tab", Lang::Es).as_deref(), Some("close"));
    for ours in ["Close tab", "~/tienda", "Terminal", ""] {
        assert_eq!(foreign(ours, Lang::En), None, "{ours}")
    }
}
/// Los literales de un código Swift con su línea, también los que van dentro de `\(…)`. No entiende los comentarios de bloque.
fn literals(source: &str) -> Vec<(usize, String)> {
    let (mut out, mut line) = (Vec::new(), 1);
    // Un literal abierto, o un `\(` con sus paréntesis pendientes.
    let (mut open, mut depth): (Vec<(usize, String)>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut c = source.chars().peekable();
    while let Some(x) = c.next() {
        line += (x == '\n') as usize;
        if open.len() > depth.len() {
            match (x, c.peek()) {
                ('\\', Some('(')) => {
                    c.next();
                    depth.push(1)
                }
                ('\\', _) => {
                    c.next();
                    open.last_mut().unwrap().1.push(' ')
                }
                ('"', _) => out.push(open.pop().unwrap()),
                _ => open.last_mut().unwrap().1.push(x),
            }
            continue;
        }
        match (x, c.peek()) {
            ('/', Some('/')) => while c.next_if(|x| *x != '\n').is_some() {},
            ('"', _) => open.push((line, String::new())),
            ('(', _) => depth.iter_mut().last().into_iter().for_each(|d| *d += 1),
            (')', _) if !depth.is_empty() => {
                *depth.last_mut().unwrap() -= 1;
                if depth.last() == Some(&0) {
                    depth.pop();
                    open.last_mut().unwrap().1.push(' ')
                }
            }
            _ => {}
        }
    }
    assert!(open.is_empty() && depth.is_empty(), "literal sin cerrar");
    out
}
#[test]
fn reads_swift_literals() {
    let found = |s| literals(s).into_iter().map(|(_, s)| s).collect::<Vec<_>>();
    assert_eq!(found(r#"a("uno \(n > 1 ? "dos" : f("tres")) \"x\" fin", "") // "no""#), ["dos", "tres", "uno    x  fin", ""]);
    assert_eq!(literals("\n\"\"\"\nhola\n\"\"\""), [(2, "".into()), (2, "\nhola\n".into()), (4, "".into())]);
}
fn is_spanish(text: &str) -> bool {
    // Los textos enteros, para los de palabras cortas o iguales en los dos idiomas: «Ver», «Panel Git».
    static WHOLE: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
    let whole = WHOLE.get_or_init(|| {
        let [es, en] = SOURCES.map(entries);
        let english: BTreeSet<_> = en.values().collect();
        es.values().filter(|v| v.contains(|c: char| c.is_uppercase()) && !english.contains(v)).cloned().collect()
    });
    text.contains(|c| "áéíóúñ¿¡«»".contains(c)) || foreign(text, Lang::En).is_some() || whole.contains(text)
}
/// Los textos de la app de Mac están en el catálogo y no en el código.
#[test]
fn swift_has_no_loose_texts() {
    let Some(root) = std::env::var_os("ANT_ROOT") else { return };
    let (mut files, mut loose) = (Vec::new(), Vec::new());
    sources(&Path::new(&root).join("Sources"), &mut files);
    // La prueba de humo habla en español; `print` y `NSLog` no los ve quien usa la app.
    for file in files.iter().filter(|f| f.extension().unwrap() == "swift" && !f.ends_with("SmokeTest.swift")) {
        let source = std::fs::read_to_string(file).unwrap();
        for (n, text) in literals(&source) {
            let internal = ["NSLog(", "print(\"AVISO"].iter().any(|x| source.lines().nth(n - 1).unwrap().contains(x));
            if !internal && is_spanish(&text) {
                loose.push(format!("{}:{n}: {text}", file.display()))
            }
        }
    }
    assert!(loose.is_empty(), "textos fuera del catálogo:\n{}", loose.join("\n"))
}
/// Cada `tr` da las variables que pide su texto.
#[test]
fn swift_gives_every_variable() {
    let Some(root) = std::env::var_os("ANT_ROOT") else { return };
    let (en, mut files, mut count) = (entries(SOURCES[1]), Vec::new(), 0);
    sources(&Path::new(&root).join("Sources"), &mut files);
    for file in files.iter().filter(|f| f.extension().unwrap() == "swift") {
        let source = std::fs::read_to_string(file).unwrap();
        for (i, start) in source.match_indices("tr(\"") {
            let (key, rest) = source[i + start.len()..].split_once('"').unwrap();
            let Some(text) = en.get(key).or(en.get(&format!("{key}.other"))) else { continue };
            let mut depth = 1;
            let end = rest.find(|c| {
                depth += (c == '(') as i32 - (c == ')') as i32;
                depth == 0
            });
            let args = &rest[..end.unwrap()];
            let given: BTreeSet<&str> = args.match_indices("\":").filter_map(|(i, _)| args[..i].rsplit_once('"')).map(|x| x.1).collect();
            let mut asked: BTreeSet<&str> = text.split('{').skip(1).filter_map(|x| x.split_once('}')).map(|x| x.0).collect();
            if en.contains_key(&format!("{key}.other")) {
                asked.insert("n");
            }
            // Este explica las variables de la opción `editor`, así que las enseña tal cual.
            if key != "config.unknown_editor" {
                assert_eq!(given, asked, "{key} en {}", file.display())
            }
            count += 1
        }
    }
    assert!(count > 250, "solo {count} llamadas")
}

/// Los literales de un código Rust con su línea.
fn rust_literals(source: &str) -> Vec<(usize, String)> {
    let (mut out, mut line, mut rest) = (Vec::new(), 1, source);
    while let Some(c) = rest.chars().next() {
        let raw = rest.strip_prefix('r').map(|r| (r, r.len() - r.trim_start_matches('#').len())).filter(|(r, n)| r[*n..].starts_with('"'));
        let size = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if let Some((r, n)) = raw {
            let (body, end) = (&r[n + 1..], format!("\"{}", "#".repeat(n)));
            let len = body.find(&end).expect("literal sin cerrar");
            out.push((line, body[..len].into()));
            1 + n + 1 + len + end.len()
        } else if c == '"' {
            let (mut text, mut it) = (String::new(), rest.char_indices().skip(1));
            loop {
                match it.next().expect("literal sin cerrar") {
                    (i, '"') => {
                        out.push((line, text));
                        break i + 1;
                    }
                    (_, '\\') => {
                        it.next();
                        text.push(' ')
                    }
                    (_, c) => text.push(c),
                }
            }
        } else if rest.starts_with("'\\") {
            3 + rest[3..].find('\'').unwrap()
        } else if c == '\'' && rest.chars().nth(2) == Some('\'') {
            rest.char_indices().nth(3).map_or(rest.len(), |x| x.0)
        } else if c.is_alphanumeric() || c == '_' {
            rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        line += rest[..size].matches('\n').count();
        rest = &rest[size..]
    }
    out
}
#[test]
fn reads_rust_literals() {
    let source = "f('\"', '\\'', 'a', \"uno \\\"x\\\"\") // \"no\"\nlet x: &'a str = r#\"dos \"y\"\"#; b\"\" 'ñ' \"tres\\\n  sigue\" \"fin\"";
    assert_eq!(rust_literals(source), [(1, "uno  x ".into()), (2, "dos \"y\"".into()), (2, "".into()), (2, "tres   sigue".into()), (3, "fin".into())]);
}
/// Los textos de la app de Linux están en el catálogo y no en el código.
#[test]
fn rust_has_no_loose_texts() {
    let Some(root) = std::env::var_os("ANT_ROOT") else { return };
    let (src, mut files, mut loose) = (Path::new(&root).join("rust/linux/src"), Vec::new(), Vec::new());
    sources(&src, &mut files);
    // La prueba interna habla en español; `expect` y `println` no los ve quien usa la app.
    for file in files.iter().filter(|f| !f.starts_with(src.join("smoke")) && !f.ends_with("smoke.rs")) {
        let source = std::fs::read_to_string(file).unwrap();
        for (n, text) in rust_literals(&source) {
            if is_spanish(&text) && !source.lines().nth(n - 1).unwrap().contains(".expect(") {
                loose.push(format!("{}:{n}: {text}", file.display()))
            }
        }
    }
    assert!(loose.is_empty(), "textos fuera del catálogo:\n{}", loose.join("\n"))
}
/// Cada `t!` da las variables que pide su texto.
#[test]
fn rust_gives_every_variable() {
    let Some(root) = std::env::var_os("ANT_ROOT") else { return };
    let (en, mut files, mut count) = (entries(SOURCES[1]), Vec::new(), 0);
    ["core", "ffi", "linux"].iter().for_each(|d| sources(&Path::new(&root).join("rust").join(d).join("src"), &mut files));
    for file in files {
        let source: String = std::fs::read_to_string(&file).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| l.to_owned() + "\n").collect();
        for (i, start) in source.match_indices("t!(\"") {
            if source[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let (key, rest) = source[i + start.len()..].split_once('"').unwrap();
            let Some(text) = en.get(key).or(en.get(&format!("{key}.other"))) else { continue };
            // Las variables van al primer nivel: `, nombre = valor`.
            let (mut depth, mut args, mut last) = (1, Vec::new(), String::new());
            for c in rest.chars() {
                depth += "([{".contains(c) as i32 - ")]}".contains(c) as i32;
                if depth == 0 || depth == 1 && c == ',' {
                    args.push(std::mem::take(&mut last))
                } else {
                    last.push(c)
                }
                if depth == 0 {
                    break;
                }
            }
            let given: BTreeSet<&str> = args.iter().filter_map(|a| a.split_once('=')).map(|(name, _)| name.trim()).collect();
            let mut asked: BTreeSet<&str> = text.split('{').skip(1).filter_map(|x| x.split_once('}')).map(|x| x.0).collect();
            if en.contains_key(&format!("{key}.other")) {
                asked.insert("n");
            }
            // Este explica las variables de la opción `editor`, así que las enseña tal cual.
            if key != "config.unknown_editor" {
                assert_eq!(given, asked, "{key} en {}", file.display())
            }
            count += 1
        }
    }
    assert!(count > 80, "solo {count} llamadas")
}
