//! Histórico de pestañas en disco, sin interfaz. Cada pestaña tiene su carpeta, con `info` y un `.ansi` por panel.
use crate::t;
use crate::session::home;
use crate::snapshot::plain;
use crate::split::Axis;
use crate::tabs::{escape, field, replace, state_path, TabColor};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: i64 = 86_400;
/// Un panel grande que no para de escribir se guarda más espaciado: de media, no más bytes por segundo que estos.
const BYTES_PER_SECOND: usize = 50_000;
const MAX_PANES: usize = 256;

/// Divisiones de una pestaña; cada hoja es la posición de su panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Panes {
    One(usize),
    Split { axis: Axis, ratio: f64, a: Box<Panes>, b: Box<Panes> },
}
impl Panes {
    fn write(&self, out: &mut String) {
        match self {
            Panes::One(i) => *out += &format!("{i} "),
            Panes::Split { axis, ratio, a, b } => {
                *out += &format!("{}{ratio} ", if *axis == Axis::Horizontal { 'h' } else { 'v' });
                a.write(out);
                b.write(out)
            }
        }
    }
    fn read(words: &mut std::str::SplitWhitespace, depth: usize) -> Option<Panes> {
        let w = words.next().filter(|_| depth < MAX_PANES)?;
        let (axis, ratio) = match w.split_at_checked(1)? {
            ("h", r) => (Axis::Horizontal, r),
            ("v", r) => (Axis::Vertical, r),
            _ => return w.parse().ok().map(Panes::One),
        };
        let ratio = ratio.parse::<f64>().ok().filter(|r| *r > 0.0 && *r < 1.0)?;
        Some(Panes::Split { axis, ratio, a: Self::read(words, depth + 1)?.into(), b: Self::read(words, depth + 1)?.into() })
    }
    pub fn leaves(&self) -> Vec<usize> {
        match self {
            Panes::One(i) => vec![*i],
            Panes::Split { a, b, .. } => [a.leaves(), b.leaves()].concat(),
        }
    }
    /// Cada panel, una vez.
    fn covers(&self, n: usize) -> bool {
        let mut l = self.leaves();
        l.sort_unstable();
        l.into_iter().eq(0..n)
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SavedPane {
    pub directory: Option<String>,
    /// Último comando ejecutado.
    pub command: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub name: Option<String>,
    pub color: Option<TabColor>,
    pub pinned: bool,
    /// El grupo que le puso el usuario.
    pub tab_group: Option<String>,
    pub layout: Panes,
    pub panes: Vec<SavedPane>,
    /// Segundos Unix.
    pub updated: i64,
    /// `None`: sigue abierta.
    pub closed: Option<i64>,
    /// Común a lo que se cerró a la vez.
    pub group: String,
    /// Lugar entre las pestañas de su ventana.
    pub order: usize,
    /// Se cerró al salir de la app, o la app no llegó a cerrarla.
    pub by_app: bool,
}
impl Entry {
    fn write(&self, run: &str) -> String {
        let mut layout = String::new();
        self.layout.write(&mut layout);
        let opt = |s: &Option<String>| s.as_deref().map(escape).unwrap_or_default();
        let mut s = format!(
            "version\t1\ntitle\t{}\nname\t{}\ncolor\t{}\npinned\t{}\nlayout\t{}\n", escape(&self.title), opt(&self.name),
            self.color.map_or("", |c| c.id()), self.pinned, layout.trim_end()
        );
        for p in &self.panes {
            s += &format!("pane\t{}\t{}\n", opt(&p.directory), opt(&p.command))
        }
        let closed = self.closed.map(|t| t.to_string()).unwrap_or_default();
        s + &format!("updated\t{}\nclosed\t{closed}\ngroup\t{}\norder\t{}\nby_app\t{}\ntab_group\t{}\nrun\t{run}\n", self.updated, self.group, self.order, self.by_app, opt(&self.tab_group))
    }
    /// La entrada y la ejecución que la guardó.
    fn read(id: &str, text: &str) -> Option<(Entry, String)> {
        let mut m: HashMap<&str, &str> = HashMap::new();
        let mut panes = Vec::new();
        for l in text.lines() {
            let (k, v) = l.split_once('\t')?;
            if k == "pane" {
                let (d, c) = v.split_once('\t')?;
                panes.push(SavedPane { directory: field(d), command: field(c) })
            } else {
                m.insert(k, v);
            }
        }
        let get = |k: &str| m.get(k).copied();
        let color = get("color")?;
        let layout = Panes::read(&mut get("layout")?.split_whitespace(), 0).filter(|l| l.covers(panes.len()))?;
        let closed = get("closed")?;
        let e = Entry {
            id: id.into(), title: field(get("title")?).unwrap_or_default(), name: field(get("name")?),
            color: if color.is_empty() { None } else { Some(TabColor::parse(color)?) }, pinned: get("pinned")? == "true", tab_group: get("tab_group").and_then(field), layout, panes,
            updated: get("updated")?.parse().ok()?, closed: if closed.is_empty() { None } else { Some(closed.parse().ok()?) },
            group: get("group")?.into(), order: get("order")?.parse().ok()?, by_app: get("by_app")? == "true",
        };
        // `run` va al final: si falta, el archivo está a medias.
        Some((e, get("run").filter(|r| valid(r))?.into()))
    }
}

/// Un identificador puede venir de un archivo: nunca forma una ruta sin pasar por aquí.
pub(crate) fn valid(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}
fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}
fn try_lock(f: &File, kind: i32) -> bool {
    unsafe { libc::flock(f.as_raw_fd(), kind | libc::LOCK_NB) == 0 }
}

pub fn history_dir() -> PathBuf {
    state_path().with_file_name("history")
}

pub struct Store {
    dir: PathBuf,
    run: String,
    /// Mientras esté abierto, las demás copias de la app saben que esta sigue viva.
    lock: File,
}
impl Store {
    pub fn open(dir: &Path) -> Result<Store, String> {
        let failed = |e: io::Error| t!("history.use_failed", path = dir.display(), error = e);
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(failed)?;
        let run = Self::fresh_id();
        let lock = OpenOptions::new().write(true).create_new(true).mode(0o600).open(dir.join(format!("run-{run}"))).map_err(failed)?;
        if !try_lock(&lock, libc::LOCK_EX) {
            return Err(failed(io::Error::last_os_error()));
        }
        Ok(Store { dir: dir.into(), run, lock })
    }
    fn fresh_id() -> String {
        static N: AtomicU32 = AtomicU32::new(0);
        format!("{:x}-{:x}-{:x}", now().as_micros() as u64, std::process::id(), N.fetch_add(1, Ordering::Relaxed))
    }
    pub fn new_id(&self) -> String {
        Self::fresh_id()
    }
    fn folder(&self, id: &str) -> Option<PathBuf> {
        valid(id).then(|| self.dir.join(id))
    }

    /// Guarda una pestaña. Un texto `None` es un panel sin cambios desde la última vez.
    pub fn save(&self, e: &Entry, texts: &[Option<String>]) -> Result<(), String> {
        let d = self.folder(&e.id).ok_or(t!("history.bad_id"))?;
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).map_err(|e| t!("history.create_failed", path = d.display(), error = e))?;
        for (i, t) in texts.iter().enumerate().filter_map(|(i, t)| Some((i, t.as_ref()?))) {
            replace(&d.join(format!("{i}.ansi")), t.as_bytes(), 0o600)?
        }
        replace(&d.join("info"), e.write(&self.run).as_bytes(), 0o600)?;
        for i in pane_files(&d).into_iter().filter(|i| *i >= e.panes.len()) {
            let _ = fs::remove_file(d.join(format!("{i}.ansi")));
        }
        // Lo que dejó a medias una ejecución que se cortó mientras escribía.
        for f in fs::read_dir(&d).into_iter().flatten().flatten().filter(|f| is_temporary(&f.file_name().to_string_lossy())) {
            let _ = fs::remove_file(f.path());
        }
        Ok(())
    }
    fn alive(&self, run: &str) -> bool {
        run == self.run || File::open(self.dir.join(format!("run-{run}"))).is_ok_and(|f| !try_lock(&f, libc::LOCK_SH))
    }
    /// Cuándo se supo por última vez de una ejecución acabada; 0 si no dejó marca. None: sigue viva.
    fn ended(&self, run: &str) -> Option<i64> {
        if self.alive(run) {
            return None;
        }
        let seen = fs::metadata(self.dir.join(format!("run-{run}"))).and_then(|m| m.modified()).ok();
        Some(seen.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs() as i64))
    }
    /// Una abierta cuya ejecución acabó en `end` se cerró entonces, aunque llevara tiempo sin cambios.
    fn as_closed(&self, mut e: Entry, run: &str, end: Option<i64>) -> Option<Entry> {
        if e.closed.is_none() {
            (e.closed, e.by_app, e.group) = (Some(e.updated.max(end?)), true, run.into())
        }
        Some(e)
    }
    fn read(&self, id: &str) -> Option<(Entry, String)> {
        Entry::read(id, &fs::read_to_string(self.folder(id)?.join("info")).ok()?)
    }
    fn ids(&self) -> Vec<String> {
        let names = fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir()));
        names.filter_map(|f| f.file_name().into_string().ok()).filter(|n| valid(n)).collect()
    }
    /// Las cerradas y la ejecución que las guardó. Si esta ya no vive, sus pestañas cuentan como cerradas al acabar ella.
    fn all_closed(&self) -> Vec<(Entry, String)> {
        let mut ended = HashMap::new();
        let mut v: Vec<_> = self.ids().iter().filter_map(|id| self.read(id)).filter_map(|(e, run)| {
            let end = if e.closed.is_some() { None } else { *ended.entry(run.clone()).or_insert_with(|| self.ended(&run)) };
            Some((self.as_closed(e, &run, end)?, run))
        }).collect();
        // Lo que se cerró a la vez va junto y en su orden.
        let mut when: HashMap<String, i64> = HashMap::new();
        for (e, _) in &v {
            let t = when.entry(e.group.clone()).or_default();
            *t = (*t).max(e.closed.unwrap_or(0))
        }
        v.sort_by(|(a, _), (b, _)| (when[&b.group], &b.group, a.order, &a.id).cmp(&(when[&a.group], &a.group, b.order, &b.id)));
        v
    }
    /// De la más reciente a la más antigua.
    pub fn closed(&self) -> Vec<Entry> {
        self.all_closed().into_iter().map(|(e, _)| e).collect()
    }
    /// Lo último que se cerró a la vez.
    pub fn last_group(&self) -> Vec<Entry> {
        let mut v = self.closed();
        let n = v.iter().take_while(|e| e.group == v[0].group).count();
        v.truncate(n);
        v
    }
    /// Las que quedaron abiertas al acabar la ejecución anterior. Sin las fijadas, que vuelven solas.
    pub fn last_session(&self) -> Vec<Entry> {
        let v: Vec<_> = self.all_closed().into_iter().filter(|(_, r)| *r != self.run).collect();
        let Some(run) = v.first().map(|(_, r)| r.clone()) else { return vec![] };
        v.into_iter().filter(|(e, r)| *r == run && e.by_app && !e.pinned).map(|(e, _)| e).collect()
    }
    pub fn get(&self, id: &str) -> Option<Entry> {
        self.read(id).map(|(e, _)| e)
    }
    /// La entrada, si se puede volver a abrir: ni está abierta aquí ni en otra copia de la app.
    pub fn reopenable(&self, id: &str) -> Option<Entry> {
        self.read(id).and_then(|(e, run)| self.as_closed(e, &run, self.ended(&run)))
    }
    /// Deja constancia de que esta ejecución sigue viva.
    pub fn touch(&self) {
        let _ = self.lock.set_modified(SystemTime::now());
    }
    pub fn text(&self, id: &str, pane: usize) -> Option<String> {
        let b = fs::read(self.folder(id)?.join(format!("{pane}.ansi"))).ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    }
    /// Busca sin distinguir mayúsculas en nombre, título, carpetas, comandos y contenido. Devuelve la línea encontrada.
    pub fn find(&self, id: &str, query: &str) -> Option<String> {
        let q = query.trim().to_lowercase();
        let e = self.get(id)?;
        let about = e.name.iter().chain([&e.title]).chain(e.panes.iter().flat_map(|p| p.directory.iter().chain(&p.command)));
        if let Some(l) = about.into_iter().find(|s| s.to_lowercase().contains(&q)) {
            return Some(l.clone());
        }
        (0..e.panes.len()).find_map(|i| {
            let text = plain(&self.text(id, i)?);
            let low = text.to_lowercase();
            // Lo más reciente está al final. Pasar a minúsculas no cambia el número de líneas.
            let at = low.rfind(&q)?;
            let start = low[..at].rfind('\n').map_or(0, |n| n + 1);
            let line = text.split('\n').nth(low[..start].matches('\n').count())?;
            let before = low[start..at].chars().count().saturating_sub(40);
            Some(line.chars().skip(before).take(200).collect::<String>().trim().into())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let d = self.folder(id).ok_or(t!("history.bad_id"))?;
        let failed = |e: io::Error| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(t!("history.delete_failed", path = d.display(), error = e)) };
        // Solo lo que escribe antTerm; con algo ajeno dentro, la carpeta se queda.
        for f in fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = f.file_name();
            let name = name.to_string_lossy();
            if name == "info" || name.ends_with(".ansi") || is_temporary(&name) {
                fs::remove_file(f.path()).or_else(failed)?
            }
        }
        fs::remove_dir(&d).or_else(|e| if e.raw_os_error() == Some(libc::ENOTEMPTY) { Ok(()) } else { failed(e) })
    }
    /// Borra las cerradas, también las que no se puedan leer.
    pub fn clear(&self) -> Result<(), String> {
        let gone = self.closed().into_iter().map(|e| e.id).chain(self.damaged(60)).map(|id| self.delete(&id));
        gone.collect::<Vec<_>>().into_iter().collect()
    }
    /// Carpetas sin `info` legible y sin cambios desde hace `age` segundos: otra copia puede estar creándola.
    fn damaged(&self, age: u64) -> Vec<String> {
        let old = |id: &String| fs::metadata(self.dir.join(id)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() >= age);
        self.ids().into_iter().filter(|id| self.read(id).is_none() && old(id)).collect()
    }
    /// Quita lo caducado y, si aún ocupa demasiado, lo más antiguo. Nunca una pestaña abierta.
    pub fn prune(&self, now: i64, days: usize, bytes: u64) {
        let old = now - days as i64 * DAY;
        // Las de ejecuciones cortadas quedan como cerradas antes de quitar su marca, que dice cuándo fue.
        let mut unsettled = Vec::new();
        for (e, run) in self.ids().iter().filter_map(|id| self.read(id)).filter(|(e, _)| e.closed.is_none()) {
            let info = self.dir.join(&e.id).join("info");
            if self.as_closed(e, &run, self.ended(&run)).is_some_and(|e| replace(&info, e.write(&run).as_bytes(), 0o600).is_err()) {
                unsettled.push(run)
            }
        }
        for id in self.damaged(days as u64 * DAY as u64) {
            let _ = self.delete(&id);
        }
        let size = |id: &str| fs::read_dir(self.dir.join(id)).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>();
        let mut total: u64 = self.ids().iter().map(|id| size(id)).sum();
        let mut v = self.closed();
        v.sort_by_key(|e| e.closed);
        for e in v {
            if e.closed.is_some_and(|t| t < old) || total > bytes {
                total = total.saturating_sub(size(&e.id));
                let _ = self.delete(&e.id);
            }
        }
        // Marcas de ejecuciones acabadas; las recientes pueden estar aún sin cerrojo.
        for f in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let aged = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 60);
            if name.strip_prefix("run-").is_some_and(|r| valid(r) && aged && !self.alive(r) && !unsettled.iter().any(|u| u == r)) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.join(format!("run-{}", self.run)));
    }
}
fn is_temporary(name: &str) -> bool {
    name.starts_with(".info.") || name.starts_with('.') && name.contains(".ansi.")
}
fn pane_files(d: &Path) -> Vec<usize> {
    let names = fs::read_dir(d).into_iter().flatten().flatten();
    names.filter_map(|f| f.file_name().to_str()?.strip_suffix(".ansi")?.parse().ok()).collect()
}

/// Espera entre guardados de un panel que ocupa `bytes`.
pub fn wait_before_save(bytes: usize) -> Duration {
    Duration::from_secs((bytes / BYTES_PER_SECOND).max(10) as u64)
}

// --- Fechas

fn local(t: i64) -> libc::tm {
    unsafe {
        let (t, mut out) = (t as libc::time_t, std::mem::zeroed());
        libc::localtime_r(&t, &mut out);
        out
    }
}
fn month(t: &libc::tm) -> &'static str {
    [
        t!("date.jan"), t!("date.feb"), t!("date.mar"), t!("date.apr"), t!("date.may"), t!("date.jun"),
        t!("date.jul"), t!("date.aug"), t!("date.sep"), t!("date.oct"), t!("date.nov"), t!("date.dec"),
    ][t.tm_mon as usize % 12]
}
fn weekday(t: &libc::tm) -> &'static str {
    [
        t!("date.sunday"), t!("date.monday"), t!("date.tuesday"), t!("date.wednesday"),
        t!("date.thursday"), t!("date.friday"), t!("date.saturday"),
    ][t.tm_wday as usize % 7]
}
fn day(t: &libc::tm) -> (i32, i32) {
    (t.tm_year, t.tm_yday)
}
/// «Hoy», «Ayer», «lunes 21 dic»; con el año si no es el actual.
pub fn day_label(t: i64, now: i64) -> String {
    let (d, today) = (local(t), local(now));
    // Desde el mediodía, restar un día no se equivoca con los cambios de hora.
    let noon = now + (12 - today.tm_hour as i64) * 3600;
    if day(&d) == day(&today) {
        t!("date.today").into()
    } else if day(&d) == day(&local(noon - DAY)) {
        t!("date.yesterday").into()
    } else if d.tm_year == today.tm_year {
        t!("date.day", weekday = weekday(&d), day = d.tm_mday, month = month(&d))
    } else {
        t!("date.day_year", weekday = weekday(&d), day = d.tm_mday, month = month(&d), year = d.tm_year + 1900)
    }
}
pub fn time_label(t: i64) -> String {
    let d = local(t);
    format!("{}:{:02}", d.tm_hour, d.tm_min)
}
/// La línea que separa lo anterior de lo nuevo.
pub fn note(t: i64) -> String {
    let d = local(t);
    t!("date.note", day = d.tm_mday, month = month(&d), year = d.tm_year + 1900, time = time_label(t))
}
pub fn unix_now() -> i64 {
    now().as_secs() as i64
}
/// La carpeta, con `~` si es la personal.
pub fn short_directory(d: &str) -> String {
    match d.strip_prefix(&home()) {
        Some(r) if r.is_empty() || r.starts_with('/') => format!("~{r}"),
        _ => d.into(),
    }
}
pub mod workspace;
