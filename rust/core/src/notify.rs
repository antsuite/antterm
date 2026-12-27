//! Avisos: el final de un comando largo y lo que piden los programas (OSC 9 y 777).
use crate::t;
use crate::card_view::running_text;
use crate::history::short_directory;
use std::time::{Duration, Instant};

/// Un comando que acabó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub command: Option<String>,
    pub directory: String,
    pub status: Option<i32>,
    pub seconds: u64,
}
/// Lo que queda en la pestaña hasta que se mira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Done,
    Failed,
    /// Lo pidió un programa.
    Asked,
}
impl Mark {
    pub fn symbol(self) -> &'static str {
        ["✓", "✗", "●"][self as usize]
    }
    /// Para el lector de pantalla.
    pub fn label(self) -> &'static str {
        [t!("notify.label_done"), t!("notify.label_failed"), t!("notify.label_asked")][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    pub mark: Mark,
}

const COMMAND: usize = 80;
const TITLE: usize = 100;
const BODY: usize = 500;
const PACE: Duration = Duration::from_secs(5);

/// Sin controles ni cambios de sentido de escritura, que engañarían sobre lo que dice.
fn clean(s: &str, max: usize) -> String {
    let s = s.replace(['\n', '\t'], " ");
    s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(max).collect::<String>().trim().into()
}

/// Cómo contar que acabó. `None` si duró menos de `after`, lo cortó el usuario o están desactivados.
/// `tab`: el nombre que le puso el usuario.
pub fn finished(e: &Finished, tab: Option<&str>, after: Option<usize>) -> Option<Notice> {
    if e.seconds < after? as u64 || e.status == Some(130) {
        return None;
    }
    let line = e.command.iter().flat_map(|c| c.lines()).map(|l| clean(l, usize::MAX)).find(|l| !l.is_empty()).unwrap_or_else(|| t!("notify.command").into());
    let short = if line.chars().count() > COMMAND { line.chars().take(COMMAND - 1).chain(['…']).collect() } else { line };
    let (mark, how) = match e.status {
        None | Some(0) => (Mark::Done, t!("notify.done").into()),
        Some(n) => (Mark::Failed, t!("notify.failed", code = n)),
    };
    let about = [how, running_text(Duration::from_secs(e.seconds)), clean(tab.unwrap_or_default(), TITLE), clean(&short_directory(&e.directory), BODY)];
    let body = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    Some(Notice { title: format!("{} {short}", mark.symbol()), body, mark })
}
/// Lo que pidió un programa. Sin título, el de la pestaña.
pub fn asked(title: Option<&str>, body: &str, tab: &str) -> Notice {
    Notice { title: title.map_or_else(|| clean(tab, TITLE), Into::into), body: body.into(), mark: Mark::Asked }
}

/// Título y texto de un OSC 9 o 777, ya limpios.
pub(crate) fn request(code: u32, arg: &str) -> Option<(Option<String>, String)> {
    let (title, body) = if code == 9 {
        // Seguido de un número del 1 al 12 es de ConEmu: barras de progreso y similares.
        let first = arg.split(';').next()?;
        if first.bytes().all(|b| b.is_ascii_digit()) && first.parse().is_ok_and(|n: u32| (1..=12).contains(&n)) {
            return None;
        }
        ("", arg)
    } else {
        let rest = arg.strip_prefix("notify;")?;
        rest.split_once(';').unwrap_or((rest, ""))
    };
    let (title, body) = (clean(title, TITLE), clean(body, BODY));
    (!title.is_empty() || !body.is_empty()).then(|| (Some(title).filter(|t| !t.is_empty()), body))
}

/// Reparte los avisos de un programa: uno cada 5 segundos.
#[derive(Default)]
pub struct Pace(Option<Instant>);
impl Pace {
    /// Lo que falta para poder avisar; cero, ya, y cuenta como hecho.
    pub fn hold(&mut self, now: Instant) -> Duration {
        let left = self.0.map_or(Duration::ZERO, |t| PACE.saturating_sub(now.saturating_duration_since(t)));
        if left.is_zero() {
            self.0 = Some(now)
        }
        left
    }
}
