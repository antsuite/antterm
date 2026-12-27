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
