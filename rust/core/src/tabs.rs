//! Pestañas, sin interfaz: colores, orden, nombres y las fijadas que vuelven al abrir la app.
use crate::t;
use crate::config::Theme;
use crate::session::home;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabColor { Red, Orange, Yellow, Green, Cyan, Blue, Purple, Gray }
impl TabColor {
    pub const ALL: [TabColor; 8] = {
        use TabColor::*;
        [Red, Orange, Yellow, Green, Cyan, Blue, Purple, Gray]
    };
    pub fn id(self) -> &'static str {
        ["red", "orange", "yellow", "green", "cyan", "blue", "purple", "gray"][self as usize]
    }
    pub fn label(self) -> &'static str {
        [
            t!("color.red"), t!("color.orange"), t!("color.yellow"), t!("color.green"), t!("color.cyan"), t!("color.blue"), t!("color.purple"), t!("color.gray"),
        ][self as usize]
    }
    pub fn parse(id: &str) -> Option<TabColor> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
    /// Sale de la paleta del tema; el naranja, que no está en ella, entre el rojo y el amarillo.
    pub fn rgb(self, t: &Theme) -> u32 {
        let p = &t.colors.palette;
        match self {
            TabColor::Red => p[1],
            TabColor::Orange => [16, 8, 0].iter().fold(0, |o, s| o | ((p[1] >> s & 0xFF) + (p[3] >> s & 0xFF)) / 2 << s),
            TabColor::Yellow => p[3],
            TabColor::Green => p[2],
            TabColor::Cyan => p[6],
            TabColor::Blue => p[4],
            TabColor::Purple => p[5],
            TabColor::Gray => p[8],
        }
    }
}

/// Colores de una pestaña en la barra.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub fill: u32,
    pub text: u32,
    /// El de la segunda línea.
    pub detail: u32,
}
fn mix(a: u32, b: u32, f: f64) -> u32 {
    [16, 8, 0].iter().fold(0, |o, s| {
        let (x, y) = ((a >> s & 0xFF) as f64, (b >> s & 0xFF) as f64);
        o | ((x + (y - x) * f).round() as u32) << s
    })
}
/// Contraste entre dos colores, de 1 a 21, como lo define WCAG.
pub fn contrast(a: u32, b: u32) -> f64 {
    let light = |c: u32| {
        let v = |s: u32| {
            let x = (c >> s & 0xFF) as f64 / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * v(16) + 0.7152 * v(8) + 0.0722 * v(0) + 0.05
    };
    let (a, b) = (light(a), light(b));
    if a > b { a / b } else { b / a }
}
/// `background`: el del terminal. El color tiñe la pestaña; el texto conserva un contraste de 4,5 siempre que se puede.
pub fn look(background: u32, color: Option<u32>, selected: bool) -> Look {
    let ink = if contrast(background, 0xFF_FFFF) >= contrast(background, 0) { 0xFF_FFFF } else { 0 };
    let plain = mix(background, ink, if selected { 0.16 } else { 0.05 });
    let mut part: f64 = match color {
        Some(_) => if selected { 0.45 } else { 0.2 },
        None => 0.0,
    };
    loop {
        let fill = color.map_or(plain, |c| mix(plain, c, part));
        let on = |from: f64| (0..=20).map(|i| mix(fill, ink, (from + i as f64 * 0.05).min(1.0))).find(|c| contrast(*c, fill) >= 4.5);
        match (on(if selected { 0.95 } else { 0.8 }), on(0.6)) {
            (Some(text), Some(detail)) => return Look { fill, text, detail },
            _ if part <= 0.0 => return Look { fill, text: ink, detail: ink },
            _ => part = (part - 0.05).max(0.0),
        }
    }
}

/// Si la carpeta actual dice algo: falso mientras el shell siga donde cayó por no existir la suya.
/// Antes de arrancar el shell, su proceso está aún en la carpeta de la app.
pub fn moved(now: &str, configured: Option<&str>) -> bool {
    let real = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| p.into());
    let app = std::env::current_dir().ok().map(|d| real(&d.to_string_lossy()));
    let now = real(now);
    now != real(&crate::session::home()) && Some(&now) != app.as_ref() && configured.is_none_or(|d| now != real(d))
}
/// Nombre en una línea, sin controles y de 100 caracteres como mucho. None: título automático.
pub fn clean_name(s: &str) -> Option<String> {
    let words: Vec<_> = s.split(|c: char| c.is_control() || c.is_whitespace()).filter(|w| !w.is_empty()).collect();
    let name: String = words.join(" ").chars().take(100).collect();
    (!name.is_empty()).then(|| name.trim_end().into())
}

// --- Fijadas entre sesiones

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SavedTab {
    pub name: Option<String>,
    pub color: Option<TabColor>,
    pub directory: Option<String>,
    /// Su entrada en el histórico: de ahí sale el contenido.
    pub history: Option<String>,
    /// El que le puso el usuario, y si estaba plegado.
    pub group: Option<String>,
    pub folded: bool,
}

pub fn state_path() -> PathBuf {
    let base = std::env::var("XDG_STATE_HOME").ok().filter(|v| v.starts_with('/')).unwrap_or_else(|| home() + "/.local/state");
    PathBuf::from(base).join("antterm/tabs")
}
pub(crate) fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}
pub(crate) fn field(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| crate::config::unescape(s))
}
/// Las líneas dañadas se saltan.
pub fn load(path: &Path) -> Vec<SavedTab> {
    let Ok(data) = std::fs::read(path) else { return vec![] };
    let line = |l: &str| {
        let mut f = l.split('\t');
        let (color, name, directory) = (f.next()?, f.next()?, f.next()?);
        let color = if color.is_empty() { None } else { Some(TabColor::parse(color)?) };
        let history = f.next().filter(|h| crate::history::valid(h)).map(Into::into);
        let group = f.next().and_then(field);
        let folded = if group.is_some() { match f.next()? { "folded" => true, "" => false, _ => return None } } else { false };
        f.next().is_none().then(|| SavedTab { name: field(name), color, directory: field(directory), history, group, folded })
    };
    String::from_utf8_lossy(&data).lines().filter(|l| !l.starts_with('#')).filter_map(line).collect()
}
pub fn save(path: &Path, tabs: &[SavedTab]) -> Result<(), String> {
    let mut s = format!("{}\n", t!("tabs.file_header"));
    for t in tabs {
        let text = |v: &Option<String>| v.as_deref().map(escape).unwrap_or_default();
        s += &format!("{}\t{}\t{}", t.color.map_or("", |c| c.id()), text(&t.name), text(&t.directory));
        if t.history.is_some() || t.group.is_some() {
            s += &format!("\t{}", t.history.as_deref().unwrap_or_default())
        }
        if t.group.is_some() {
            s += &format!("\t{}\t{}", text(&t.group), if t.folded { "folded" } else { "" })
        }
        s.push('\n')
    }
    replace(path, s.as_bytes(), 0o600)
}

/// Escribe un archivo entero de una vez: si algo falla, queda el que había.
pub(crate) fn replace(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let failed = |e: std::io::Error| t!("common.write_failed", path = path.display(), error = e);
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(failed)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = dir.join(format!(".{name}.{}", std::process::id()));
    let write = || {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&temp)?;
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&temp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        failed(e)
    })
}
