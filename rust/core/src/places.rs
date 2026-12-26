//! Rutas de archivo en el texto del terminal, con su línea: `src/app.ts:42:7`. Reconocerlas no toca el disco; saber si existen, sí.
use crate::cards::{Card, CardState};
use crate::parser::percent_decode;
use crate::selection::{GridPoint, SearchMatch};
use crate::session::home;
use crate::terminal::Terminal;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Las que se miran como mucho en una tarjeta.
const MAX: usize = 2000;
const MAX_PATH: usize = 1024;

/// Algo que parece una ruta. Hasta `resolve` no se sabe si lo es.
#[derive(Clone, Debug, PartialEq)]
pub struct FilePlace {
    /// Lecturas posibles, por orden de preferencia.
    pub paths: Vec<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub span: SearchMatch,
    /// Donde se ejecutó el comando que la escribió, si se sabe.
    pub directory: Option<String>,
}
impl FilePlace {
    /// El archivo, si existe. `fallback`: la carpeta que vale si no se sabe la del comando. Toca el disco.
    pub fn resolve(&self, fallback: Option<&str>) -> Option<PathBuf> {
        self.resolve_in(&roots(self.directory.as_deref().or(fallback)))
    }
    fn resolve_in(&self, roots: &[PathBuf]) -> Option<PathBuf> {
        self.paths.iter().find_map(|p| {
            let p = match p.strip_prefix("~/") {
                Some(rest) => Path::new(&home()).join(rest),
                None => PathBuf::from(p),
            };
            if p.is_absolute() {
                return file(p);
            }
            roots.iter().find_map(|r| file(r.join(&p)))
        })
    }
}
/// Solo archivos normales, y sin `..` ni `.` en la ruta.
fn file(p: PathBuf) -> Option<PathBuf> {
    if !p.metadata().ok()?.is_file() {
        return None;
    }
    if p.components().any(|c| c == Component::ParentDir) {
        return p.canonicalize().ok();
    }
    Some(p.components().collect())
}
/// La carpeta y las que la contienen hasta la del repositorio: cargo y otros escriben las rutas desde la raíz del proyecto.
fn roots(dir: Option<&str>) -> Vec<PathBuf> {
    let Some(dir) = dir.map(Path::new).filter(|d| d.is_absolute()) else { return Vec::new() };
    match dir.ancestors().position(|d| d.join(".git").exists()) {
        Some(n) => dir.ancestors().take(n + 1).map(Into::into).collect(),
        None => vec![dir.into()],
    }
}
/// Las que existen, sin repetir línea ni entrar en dependencias: posición en `v` y archivo. Toca el disco.
pub fn errors(v: &[FilePlace], fallback: Option<&str>) -> Vec<(usize, PathBuf)> {
    let (mut seen, mut known) = (HashSet::new(), Vec::<(Option<&str>, Vec<PathBuf>)>::new());
    let mut out = Vec::new();
    for (i, p) in v.iter().enumerate().filter(|(_, p)| p.line.is_some()) {
        let dir = p.directory.as_deref().or(fallback);
        let at = known.iter().position(|k| k.0 == dir).unwrap_or_else(|| {
            known.push((dir, roots(dir)));
            known.len() - 1
        });
        let Some(f) = p.resolve_in(&known[at].1).filter(|f| !is_dependency(f)) else { continue };
        if seen.insert((f.clone(), p.line)) {
            out.push((i, f))
        }
    }
    out
}
fn is_dependency(p: &Path) -> bool {
    let s = p.to_string_lossy();
    // La biblioteca de Go está donde esté instalado; tu código también puede vivir en una carpeta `src`.
    if s.ends_with(".go") && p.ancestors().any(|d| d.ends_with("src") && d.join("runtime/proc.go").is_file()) {
        return true;
    }
    ["/node_modules/", "/site-packages/", "/dist-packages/", "/.cargo/registry/", "/.cargo/git/", "/.rustup/", "/go/pkg/mod/"].iter().any(|d| s.contains(d))
}

// --- Reconocer

/// Un trozo de línea sin espacios ni comillas, ya entendido.
struct Token {
    from: usize,
    to: usize,
    paths: Vec<String>,
    line: Option<usize>,
    column: Option<usize>,
}
fn number(c: &[char], at: usize) -> Option<(usize, usize)> {
    let n = c[at.min(c.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let v = c[at.min(c.len())..][..n].iter().collect::<String>().parse().ok().filter(|v| (1..100_000_000).contains(v))?;
    // «12abc» no es un número de línea.
    c.get(at + n).is_none_or(|c| !c.is_alphanumeric() && *c != '_').then_some((v, at + n))
}
/// Línea y columna separadas por `sep`, y dónde acaban.
fn position(c: &[char], at: usize, sep: char) -> Option<(usize, Option<usize>, usize)> {
    let (line, end) = number(c, at)?;
    match c.get(end).filter(|x| **x == sep).and_then(|_| number(c, end + 1)) {
        Some((col, end)) => Some((line, Some(col), end)),
        None => Some((line, None, end)),
    }
}
fn token(c: &[char], mut from: usize, mut to: usize) -> Option<Token> {
    while from < to && "([{,;".contains(c[from]) {
        from += 1
    }
    // La puntuación final suele ser de la frase.
    while from < to {
        let (last, t) = (c[to - 1], &c[from..to]);
        let open = match last { ')' => '(', ']' => '[', '}' => '{', _ => '\0' };
        if !(".,;:!?".contains(last) || open != '\0' && !t.contains(&open)) {
            break;
        }
        to -= 1
    }
    let t = &c[from..to];
    let text = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let whole = text(0, t.len());
    let url = whole.starts_with("file://");
    if whole.contains("://") && !url {
        return None;
    }
    // `file://equipo/ruta`: la ruta empieza en la barra siguiente.
    let skip = if url { 7 + t[7..].iter().position(|c| *c == '/')? } else { 0 };
    let mut end = t.len();
    let (mut line, mut column, mut stop) = (None, None, t.len());
    for k in skip + 1..t.len() {
        let found = match t[k] {
            ':' if t.get(k + 1) == Some(&'[') => position(t, k + 2, ','),
            ':' => position(t, k + 1, ':'),
            '(' => position(t, k + 1, ',').filter(|f| t.get(f.2) == Some(&')')).map(|f| (f.0, f.1, f.2 + 1)),
            _ => None,
        };
        if let Some(f) = found {
            (line, column, stop, end) = (Some(f.0), f.1, f.2, k);
            break;
        }
    }
    let mut path = text(skip, end);
    if let Some(i) = path.find("::") {
        path.truncate(i) // pytest: archivo::prueba
    }
    if url {
        path = percent_decode(&path)
    }
    if path.len() > MAX_PATH || !path.chars().any(char::is_alphabetic) || path.chars().any(char::is_control) {
        return None;
    }
    let mut paths = vec![path.clone()];
    // Los diffs de Git ponen `a/` y `b/` delante.
    if ["a/", "b/", "c/", "i/", "o/", "w/"].iter().any(|p| path.starts_with(p)) {
        paths.push(path[2..].into())
    }
    // `--config=ruta`, `función(ruta`
    paths.extend(path.rfind(['=', '(', '@']).map(|i| path[i + 1..].to_string()));
    paths.retain(|p| !p.is_empty());
    Some(Token { from, to: from + stop, paths, line, column })
}
/// `, line 12` tras la ruta, como en Python o PHP.
fn line_after(c: &[char], at: usize) -> Option<usize> {
    let rest = &c[at.min(c.len())..];
    [", line ", " on line ", " line "].iter().find_map(|s| {
        let n = s.chars().count();
        rest.iter().take(n).copied().eq(s.chars()).then(|| number(rest, n)).flatten().map(|f| f.0)
    })
}
/// Lo que parece una ruta en una línea entera. `header`: la ruta que eslint pone sola encima de sus errores.
fn scan(cells: &[(char, GridPoint)], header: Option<&str>) -> Vec<FilePlace> {
    const QUOTES: &str = "\"'`";
    let c: Vec<char> = cells.iter().map(|c| c.0).collect();
    let mut out = Vec::new();
    let mut add = |paths, line, column, from: usize, to: usize| out.push(FilePlace { paths, line, column, span: SearchMatch { start: cells[from].1, end: cells[to - 1].1 }, directory: None });
    let first = c.iter().take_while(|c| c.is_whitespace()).count();
    if let Some((h, (line, Some(column), end))) = header.filter(|_| first > 0).zip(position(&c, first, ':')) {
        if c.get(end).is_some_and(|c| c.is_whitespace()) {
            add(vec![h.into()], Some(line), Some(column), first, end)
        }
    }
    // Lo que hay entre comillas, si tiene espacios: también puede ser una ruta entera.
    let mut quoted: Option<(usize, Option<Token>)> = None;
    let mut i = 0;
    while i < c.len() {
        if QUOTES.contains(c[i]) {
            quoted = quoted.filter(|q| q.0 > i);
            if quoted.is_none() {
                let n = c[i + 1..].iter().take(MAX_PATH).position(|x| *x == c[i]);
                let inside = n.map(|n| (i + 1 + n, &c[i + 1..i + 1 + n])).filter(|q| q.1.iter().any(|c| *c == ' ') && q.1.iter().any(|c| "./".contains(*c)));
                quoted = inside.map(|(end, _)| (end, token(&c, i + 1, end)))
            }
        }
        if c[i].is_whitespace() || QUOTES.contains(c[i]) || "<>|│".contains(c[i]) {
            i += 1;
            continue;
        }
        let end = i + c[i..].iter().take_while(|c| !c.is_whitespace() && !QUOTES.contains(**c) && !"<>|│".contains(**c)).count();
        let inside = quoted.as_ref().filter(|q| q.0 >= end);
        if let Some(mut t) = token(&c, i, end) {
            let after = inside.map_or(end, |q| q.0);
            let after = after + c.get(after).is_some_and(|c| QUOTES.contains(*c)) as usize;
            if let Some(q) = inside.and_then(|q| q.1.as_ref()) {
                t.paths.splice(0..0, q.paths.iter().cloned());
                (t.line, t.column) = if t.line.is_some() { (t.line, t.column) } else { (q.line, q.column) }
            }
            let line = t.line.or_else(|| line_after(&c, after));
            add(t.paths, line, t.column, t.from, t.to)
        }
        i = end
    }
    out
}
/// Si una línea es solo una ruta, como la que eslint pone encima de los errores de cada archivo.
fn header(cells: &[(char, GridPoint)]) -> Option<String> {
    let s: String = cells.iter().take(MAX_PATH).map(|c| c.0).collect();
    let s = s.trim_end();
    (!s.starts_with(char::is_whitespace) && s.contains(['/', '.']) && !s.contains(": ") && s.len() < MAX_PATH).then(|| s.into())
}
fn is_blank(cells: &[(char, GridPoint)]) -> bool {
    cells.iter().all(|c| c.0.is_whitespace())
}
/// Lo que escribe otra máquina: sus rutas podrían coincidir con archivos de esta.
fn is_remote(c: &Card) -> bool {
    const REMOTE: [&str; 5] = ["ssh", "slogin", "mosh", "autossh", "sshpass"];
    const WRAPPERS: [&str; 9] = ["sudo", "doas", "env", "command", "exec", "time", "nohup", "nice", "caffeinate"];
    let base = |w: &str| w.rsplit('/').next().unwrap_or_default().to_string();
    c.command.as_deref().unwrap_or_default().split([';', '&', '|', '(', '\n']).any(|part| {
        // `A=1 orden`
        let mut words = part.split_whitespace().skip_while(|w| w.contains('=')).map(base);
        let Some(first) = words.next() else { return false };
        REMOTE.contains(&first.as_str()) || WRAPPERS.contains(&first.as_str()) && words.take(6).any(|w| REMOTE.contains(&w.as_str()))
    })
}

impl Terminal {
    /// Como `logical_line`, con todos los caracteres de cada celda: un acento puede ir aparte de su letra.
    fn whole_line(&self, n: usize) -> Option<(Vec<(char, GridPoint)>, usize, usize)> {
        let (cells, a, b) = self.logical_line(n)?;
        let cell = |p: GridPoint| self.line(p.line).and_then(|l| l.cells.get(p.col)).filter(|c| c.is_cluster());
        if !cells.iter().any(|c| cell(c.1).is_some()) {
            return Some((cells, a, b));
        }
        let mut out = Vec::with_capacity(cells.len() + 16);
        for (first, p) in cells {
            match cell(p) {
                Some(c) => out.extend(c.text().chars().map(|x| (x, p))),
                None => out.push((first, p)),
            }
        }
        Some((out, a, b))
    }
    /// Lo que parece una ruta bajo un punto.
    pub fn place_at(&self, p: GridPoint) -> Option<FilePlace> {
        let card = self.card_at(p.line).filter(|c| self.cards_active() && c.state != CardState::Loose);
        if card.is_some_and(is_remote) {
            return None;
        }
        let (cells, start, _) = self.whole_line(p.line)?;
        let found = |h: Option<&str>| scan(&cells, h).into_iter().find(|f| f.span.start <= p && p <= f.span.end);
        let mut out = self.line(p.line).and_then(|l| l.cells.get(p.col)).and_then(|c| self.link(c.link)).filter(|u| u.starts_with("file://")).and_then(|u| {
            let c: Vec<char> = u.chars().collect();
            let t = token(&c, 0, c.len())?;
            Some(FilePlace { paths: t.paths, line: t.line, column: t.column, span: self.link_span(p), directory: None })
        });
        if out.is_none() {
            out = found(None)
        }
        if out.is_none() && cells.first().is_some_and(|c| c.0.is_whitespace()) {
            // Hacia arriba hasta la línea que solo tiene la ruta.
            let mut y = start;
            for _ in 0..500 {
                let Some((above, a, _)) = y.checked_sub(1).and_then(|y| self.whole_line(y)).filter(|l| !is_blank(&l.0)) else { break };
                if !above[0].0.is_whitespace() {
                    out = header(&above).and_then(|h| found(Some(&h)));
                    break;
                }
                y = a
            }
        }
        let mut out = out?;
        out.directory = card.map(|c| c.directory.clone()).filter(|d| !d.is_empty());
        Some(out)
    }
    /// Las celdas seguidas del mismo enlace en su fila.
    fn link_span(&self, p: GridPoint) -> SearchMatch {
        let cells = self.line(p.line).map_or(&[][..], |l| &l.cells);
        let same = |x: &usize| cells.get(*x).is_some_and(|c| c.link == cells[p.col].link);
        let a = (0..p.col).rev().take_while(same).last().unwrap_or(p.col);
        let b = (p.col..cells.len()).take_while(same).last().unwrap_or(p.col);
        SearchMatch { start: GridPoint::new(p.line, a), end: GridPoint::new(p.line, b) }
    }
    /// Las que llevan número de línea en la salida de una tarjeta, de arriba abajo.
    pub fn card_places(&self, id: u32) -> Vec<FilePlace> {
        let mut out = Vec::new();
        let Some((c, from)) = self.card(id).filter(|c| !self.is_alt() && !is_remote(c)).and_then(|c| Some((c, c.output?))) else { return out };
        let next = self.cards().rev().take_while(|n| n.id != id).last();
        let end = next.map_or(self.first_abs() + self.total_lines(), |n| n.start);
        let (mut y, mut above) = (from, None);
        while y < end && out.len() < MAX {
            let Some((cells, _, last)) = self.whole_line(y) else { break };
            out.extend(scan(&cells, above.as_deref()).into_iter().filter(|p| p.line.is_some()).map(|p| FilePlace { directory: Some(c.directory.clone()).filter(|d| !d.is_empty()), ..p }));
            if is_blank(&cells) {
                above = None
            } else if !cells[0].0.is_whitespace() {
                above = header(&cells)
            }
            y = last + 1
        }
        out.truncate(MAX);
        out
    }
    /// La tarjeta cuyos errores recorre el teclado: la seleccionada o, si no hay, la última que falló y los tiene.
    pub fn error_card(&self, selected: Option<u32>) -> Option<u32> {
        if !self.cards_active() {
            return None;
        }
        match selected {
            Some(id) => Some(id).filter(|id| !self.card_places(*id).is_empty()),
            None => self.cards().rev().find(|c| c.errors > 0).map(|c| c.id),
        }
    }
    /// Tarjetas que acaban de fallar, con lo que hay que mirar en ellas. Se vacía al llamarla.
    pub(crate) fn take_failed(&mut self) -> Vec<(u32, Vec<FilePlace>)> {
        let ids = self.take_failed_cards();
        ids.into_iter().map(|id| (id, self.card_places(id))).filter(|p| !p.1.is_empty()).collect()
    }
}
