//! Tareas del proyecto: lo que se puede lanzar desde una carpeta. Solo lee los archivos: preguntar a cada
//! herramienta ejecutaría código del proyecto.
use crate::git::json::Json;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Archivo y nombre; no cambia entre una lectura y otra.
    pub id: String,
    pub name: String,
    /// Su descripción o, sin ella, lo que ejecuta.
    pub detail: String,
    /// Archivo, relativo a la carpeta.
    pub source: String,
    pub command: String,
    /// Le faltan parámetros: se escribe sin ejecutar.
    pub needs_args: bool,
}
impl Task {
    /// Lo que se escribe en el shell.
    pub fn text(&self) -> String {
        if self.needs_args { format!("{} ", self.command) } else { self.command.clone() }
    }
}

const MAX_TASKS: usize = 500;
const MAX_FILE: u64 = 1 << 20;
const SKIPPED: [&str; 5] = ["node_modules", "target", "vendor", "dist", "build"];

/// Las de la carpeta, las de encima dentro del proyecto y las de sus carpetas. Toca el disco.
pub fn find(dir: &Path) -> Vec<Task> {
    find_in(dir, Path::new(&crate::session::home()))
}
pub(crate) fn find_in(dir: &Path, home: &Path) -> Vec<Task> {
    let Ok(dir) = dir.canonicalize() else { return vec![] };
    let home = home.canonicalize().unwrap_or_else(|_| home.into());
    let mut places: Vec<(PathBuf, String)> = reach(&dir, &home).iter().enumerate().map(|(i, d)| (d.to_path_buf(), vec![".."; i].join("/"))).collect();
    places.extend(children(&dir, &home).into_iter().map(|n| (dir.join(&n), n)));
    let mut all = Vec::new();
    for (at, rel) in places {
        read_folder(&at, &rel, &home, &mut all);
        if all.len() >= MAX_TASKS {
            break;
        }
    }
    all.truncate(MAX_TASKS);
    all
}
/// La carpeta y las de encima hasta la raíz del repositorio. Sin repositorio, hasta la personal sin contarla; fuera de
/// ella, ninguna: ahí puede escribir cualquiera, como en /tmp.
fn reach<'a>(dir: &'a Path, home: &Path) -> Vec<&'a Path> {
    let repository = dir.ancestors().find(|d| d.join(".git").exists());
    dir.ancestors()
        .take_while(|d| match repository {
            Some(r) => d.starts_with(r),
            None => *d == dir || d.starts_with(home) && *d != home,
        })
        .collect()
}
fn children(dir: &Path, home: &Path) -> Vec<String> {
    // Entrar en Documentos o Descargas desde la personal haría que macOS pidiera permiso.
    if home.starts_with(dir) {
        return vec![];
    }
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && !SKIPPED.contains(&n.as_str()) && valid(n))
        .collect();
    v.sort();
    v.truncate(200);
    v
}
/// Solo archivos normales, porque abrir una tubería podría bloquear.
fn read(p: &Path) -> Option<String> {
    if !p.metadata().ok().filter(|m| m.len() <= MAX_FILE)?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    std::fs::File::open(p).ok()?.take(MAX_FILE).read_to_end(&mut b).ok()?;
    let s = String::from_utf8_lossy(&b);
    Some(s.strip_prefix('\u{feff}').unwrap_or(&s).into())
}
fn first(dir: &Path, names: &[&'static str]) -> Option<(&'static str, String)> {
    names.iter().find_map(|n| Some((*n, read(&dir.join(n))?)))
}

struct Found {
    name: String,
    detail: String,
    needs_args: bool,
}
fn found(name: &str, detail: &str) -> Found {
    Found { name: name.into(), detail: detail.into(), needs_args: false }
}
/// `rel`: cómo se llega a `at` desde la carpeta del shell; vacío si es la misma.
fn read_folder(at: &Path, rel: &str, home: &Path, out: &mut Vec<Task>) {
    let mut add = |file: &str, tasks: Vec<Found>, command: &dyn Fn(&str) -> String| {
        let source = if rel.is_empty() { file.into() } else { format!("{rel}/{file}") };
        // just admite una receta por sistema con el mismo nombre.
        let mut seen = HashSet::new();
        out.extend(tasks.into_iter().filter(|t| valid(&t.name) && seen.insert(t.name.clone())).map(|t| Task {
            id: format!("{}\0{}", at.join(file).display(), t.name),
            command: command(&t.name),
            detail: one_line(&t.detail),
            source: source.clone(),
            name: t.name,
            needs_args: t.needs_args,
        }))
    };
    // La opción con la que cada herramienta trabaja en otra carpeta.
    let there = |option: &str, file: &str| match (rel, file) {
        ("", _) => String::new(),
        (_, "") => format!(" {option}{}", quote(rel)),
        _ => format!(" {option}{}", quote(&format!("{rel}/{file}"))),
    };
    if let Some(s) = read(&at.join("package.json")) {
        let tool = node_manager(at, home);
        let option = match tool {
            "npm" => "--prefix ",
            "pnpm" => "-C ",
            "yarn" => "--cwd ",
            _ => "--cwd=",
        };
        add("package.json", node(&s), &|n| format!("{tool}{} run {}", there(option, ""), quote(n)))
    }
    if let Some((f, s)) = first(at, &["GNUmakefile", "makefile", "Makefile"]) {
        // Donde no se distinguen mayúsculas, se enseña el nombre de siempre.
        let f = if f == "makefile" && same_file(&at.join(f), &at.join("Makefile")) { "Makefile" } else { f };
        add(f, make(&s), &|n| format!("make{} {}", there("-C ", ""), quote(n)))
    }
    if let Some((f, s)) = first(at, &["justfile", "Justfile", ".justfile"]) {
        add(f, just(&s), &|n| format!("just{} {}", there("--justfile ", f), quote(n)))
    }
    if let Some((f, s)) = first(at, &["Taskfile.yml", "taskfile.yml", "Taskfile.yaml", "taskfile.yaml", "Taskfile.dist.yml", "Taskfile.dist.yaml"]) {
        // En macOS puede ser el mismo archivo con otras mayúsculas; da igual cuál se nombre.
        let f = std::fs::read_dir(at).into_iter().flatten().flatten().find_map(|e| e.file_name().into_string().ok().filter(|n| n.eq_ignore_ascii_case(f))).unwrap_or(f.into());
        add(&f, taskfile(&s), &|n| format!("task{} {}", there("-d ", ""), quote(n)))
    }
    if let Some(s) = read(&at.join("Cargo.toml")) {
        let bin = at.join("src/main.rs").is_file() || at.join("src/bin").is_dir() || s.contains("[[bin]]");
        add("Cargo.toml", fixed(&["build", "check", "test"], bin), &|n| format!("cargo {n}{}", there("--manifest-path ", "Cargo.toml")))
    }
    if read(&at.join("go.mod")).is_some() {
        add("go.mod", fixed(&["build", "test", "vet"], at.join("main.go").is_file()), &|n| format!("go {n}{} {}", there("-C ", ""), if n == "run" { "." } else { "./..." }))
    }
    if let Some(s) = read(&at.join("Package.swift")) {
        add("Package.swift", fixed(&["build", "test"], s.contains(".executableTarget(")), &|n| format!("swift {n}{}", there("--package-path ", "")))
    }
    if let Some(s) = read(&at.join("composer.json")) {
        add("composer.json", composer(&s), &|n| format!("composer{} run {}", there("-d ", ""), quote(n)))
    }
}
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((a.metadata(), b.metadata()), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()))
}
fn fixed(names: &[&str], run: bool) -> Vec<Found> {
    names.iter().chain(run.then_some(&"run")).map(|n| found(n, "")).collect()
}

/// Un nombre que se puede poner en un comando. Con un guion delante sería una opción.
fn valid(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 200 && !name.starts_with('-') && !name.chars().any(|c| c.is_control() || c == '\\')
}
/// Vale para sh, bash, zsh y fish.
pub(crate) fn quote(s: &str) -> String {
    if s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-./:@+,".contains(&b)) {
        return s.into();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}
fn one_line(s: &str) -> String {
    let s: String = s.chars().take(1000).map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

// --- Lectores

fn node_manager(at: &Path, home: &Path) -> &'static str {
    const LOCKS: [(&str, &str); 5] = [("pnpm-lock.yaml", "pnpm"), ("yarn.lock", "yarn"), ("bun.lock", "bun"), ("bun.lockb", "bun"), ("package-lock.json", "npm")];
    reach(at, home).iter().find_map(|d| {
        let own = read(&d.join("package.json")).and_then(|s| Json::parse(&s)).and_then(|j| {
            let own = j.text("packageManager").split('@').next()?.to_string();
            ["npm", "pnpm", "yarn", "bun"].into_iter().find(|t| *t == own)
        });
        own.or_else(|| LOCKS.iter().find(|(f, _)| d.join(f).is_file()).map(|l| l.1))
    }).unwrap_or("npm")
}
fn scripts(j: &Json) -> &[(String, Json)] {
    match j.get("scripts") {
        Some(Json::Object(o)) => o,
        _ => &[],
    }
}
fn node(s: &str) -> Vec<Found> {
    let Some(j) = Json::parse(s) else { return vec![] };
    let all = scripts(&j);
    // Los que se lanzan solos antes o después de otro.
    let hook = |n: &str| ["pre", "post"].iter().any(|p| n.strip_prefix(p).is_some_and(|r| all.iter().any(|(k, _)| k == r)));
    all.iter().filter(|(n, _)| !hook(n)).filter_map(|(n, v)| if let Json::Text(t) = v { Some(found(n, t)) } else { None }).collect()
}
fn composer(s: &str) -> Vec<Found> {
    let Some(j) = Json::parse(s) else { return vec![] };
    let about = j.get("scripts-descriptions");
    scripts(&j).iter().filter(|(n, _)| !n.starts_with("pre-") && !n.starts_with("post-")).map(|(n, v)| {
        let runs = match v {
            Json::Text(t) => t.clone(),
            Json::List(l) => l.iter().filter_map(|x| if let Json::Text(t) = x { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join(" && "),
            _ => String::new(),
        };
        let about = about.map_or("", |a| a.text(n));
        found(n, if about.is_empty() { &runs } else { about })
    }).collect()
}

fn make(s: &str) -> Vec<Found> {
    let joined = s.replace("\\\r\n", " ").replace("\\\n", " ");
    // Nombres de una regla y lo que va detrás de los dos puntos; nada si es otra cosa.
    fn rule(line: &str) -> Option<(&str, &str)> {
        if line.starts_with('\t') {
            return None;
        }
        let code = line.split('#').next()?;
        let (names, rest) = code.split_once(':')?;
        let word = names.split_whitespace().next()?;
        let value = rest.split(';').next()?;
        // Variables, también las de un solo objetivo.
        let other = names.contains(['=', '$']) || value.contains('=') || ["include", "-include", "ifeq", "ifneq", "export", "vpath"].contains(&word);
        (!other).then_some((names, rest))
    }
    let phony: Vec<&str> = joined.lines().filter_map(rule).filter(|r| r.0.trim() == ".PHONY").flat_map(|r| r.1.split_whitespace()).collect();
    let (mut out, mut about, mut defining) = (Vec::<Found>::new(), "", false);
    for line in joined.lines() {
        let word = line.split_whitespace().next().unwrap_or("");
        if defining || word == "define" {
            defining = word != "endef";
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            about = c.trim_matches(['#', ' ', '\t', '-', '=']);
            continue;
        }
        let above = std::mem::take(&mut about);
        let Some((names, _)) = rule(line) else { continue };
        let own = line.split_once("##").map_or("", |c| c.1.trim());
        let detail = if own.is_empty() { above } else { own };
        for n in names.split_whitespace() {
            if n.starts_with('.') || n.contains('%') || n.contains(['/', '.']) && !phony.contains(&n) {
                continue;
            }
            match out.iter_mut().find(|f| f.name == n) {
                Some(f) if f.detail.is_empty() => f.detail = detail.into(),
                Some(_) => {}
                None => out.push(found(n, detail)),
            }
        }
    }
    out
}

fn just(s: &str) -> Vec<Found> {
    let (mut out, mut about, mut private) = (Vec::new(), "", false);
    for line in s.lines() {
        if line.starts_with([' ', '\t']) {
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            about = c.trim();
            continue;
        }
        if line.starts_with('[') {
            private |= line.contains("private");
            continue;
        }
        let (above, hidden) = (std::mem::take(&mut about), std::mem::take(&mut private));
        let line = line.strip_prefix('@').unwrap_or(line);
        let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(line.len());
        let (name, rest) = line.split_at(end);
        let Some(needs_args) = parameters(rest) else { continue };
        if !hidden && !name.is_empty() && !name.starts_with('_') {
            out.push(Found { needs_args, ..found(name, above) })
        }
    }
    out
}
/// Si alguno es obligatorio; nada si la línea no es una receta.
fn parameters(s: &str) -> Option<bool> {
    let (mut quote, mut depth, mut plain) = (None, 0, String::new());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match (quote, c) {
            (Some(q), _) => {
                if c == q {
                    quote = None
                }
            }
            (None, '\'' | '"' | '`') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ':') if depth == 0 => {
                // `nombre := valor` es una variable.
                return (it.peek() != Some(&'=')).then(|| plain.split_whitespace().any(|p| !p.contains('=') && !p.starts_with('*')));
            }
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    None
}

/// Lo justo de YAML para los nombres y descripciones de `tasks`.
fn taskfile(s: &str) -> Vec<Found> {
    let (mut out, mut inside, mut level, mut inner) = (Vec::<(Found, bool)>::new(), false, 0, 0);
    for line in s.lines() {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            inside = text.split('#').next().is_some_and(|t| t.trim_end() == "tasks:");
            (level, inner) = (0, 0);
            continue;
        }
        if !inside {
            continue;
        }
        if level == 0 {
            level = indent
        }
        let Some((key, value)) = entry(text) else { continue };
        if indent == level {
            inner = 0;
            out.push((found(&key, &value), key.contains('*')))
        } else if let Some((task, hidden)) = out.last_mut() {
            if inner == 0 {
                inner = indent
            }
            match key.as_str() {
                "desc" if indent == inner => task.detail = value,
                "internal" if indent == inner => *hidden |= value == "true",
                _ => {}
            }
        }
    }
    out.into_iter().filter(|t| !t.1).map(|t| t.0).collect()
}
/// `clave: valor`, con o sin comillas.
fn entry(s: &str) -> Option<(String, String)> {
    fn quoted(s: &str) -> Option<(&str, &str)> {
        let q = s.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        s[1..].split_once(q)
    }
    let (key, value) = match quoted(s) {
        Some((k, rest)) => (k, rest.trim_start().strip_prefix(':')?),
        None => s.split_once(": ").or_else(|| Some((s.strip_suffix(':')?, "")))?,
    };
    let value = value.trim();
    let value = quoted(value).map_or_else(|| value.split(" #").next().unwrap_or("").trim(), |v| v.0);
    // Anclas, bloques y comentarios no dicen nada.
    let value = if value.starts_with(['#', '&', '|', '>', '{', '[']) { "" } else { value };
    Some((key.trim().into(), value.into()))
}

// --- Lista

/// Índices de las que llevan todas las palabras, las mejores primero. `recent`: identificadores, el último delante.
pub fn matching(tasks: &[Task], query: &str, recent: &[String]) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut v: Vec<(usize, usize, usize)> = tasks.iter().enumerate().filter_map(|(i, t)| {
        let name = t.name.to_lowercase();
        let all = format!("{name} {} {} {}", t.source, t.detail, t.command).to_lowercase();
        let rank = if name.starts_with(&query) { 0 } else if words.iter().all(|w| name.contains(w)) { 1 } else { 2 };
        let age = recent.iter().position(|r| *r == t.id).unwrap_or(usize::MAX);
        words.iter().all(|w| all.contains(w)).then_some((rank, age, i))
    }).collect();
    v.sort();
    v.into_iter().map(|x| x.2).collect()
}
