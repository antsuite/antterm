use crate::catalog::{parse, render, Entries, Vars, SOURCES};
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
/// Palabras del catálogo español que no salen en el inglés.
fn spanish_words() -> BTreeSet<String> {
    let words = |s: &str| entries(s).values().flat_map(|v| split_words(v)).collect::<BTreeSet<_>>();
    let [es, en] = SOURCES.map(words);
    es.difference(&en).cloned().collect()
}
fn split_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 3).map(str::to_lowercase).collect()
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
/// Los textos de la app de Mac están en el catálogo y no en el código.
#[test]
fn swift_has_no_loose_texts() {
    let Some(root) = std::env::var_os("ANT_ROOT") else { return };
    let (spanish, mut files, mut loose) = (spanish_words(), Vec::new(), Vec::new());
    sources(&Path::new(&root).join("Sources"), &mut files);
    // La prueba de humo habla en español; `print` y `NSLog` no los ve quien usa la app.
    for file in files.iter().filter(|f| f.extension().unwrap() == "swift" && !f.ends_with("SmokeTest.swift")) {
        let source = std::fs::read_to_string(file).unwrap();
        for (n, text) in literals(&source) {
            let internal = ["NSLog(", "print(\"AVISO"].iter().any(|x| source.lines().nth(n - 1).unwrap().contains(x));
            if !internal && (text.contains(|c| "áéíóúñ¿¡«»".contains(c)) || split_words(&text).iter().any(|w| spanish.contains(w))) {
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
            assert_eq!(given, asked, "{key} en {}", file.display());
            count += 1
        }
    }
    assert!(count > 250, "solo {count} llamadas")
}
