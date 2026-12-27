//! En qué idioma se muestra antTerm. Se decide una vez, al arrancar.
use crate::config::{language_in, Config};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}
impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Es, Lang::En];

    pub fn id(self) -> &'static str {
        ["es", "en"][self as usize]
    }
    /// El valor exacto de la opción `language`.
    pub fn from_id(id: &str) -> Option<Lang> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }
    /// De una etiqueta como `es`, `es_CO.UTF-8` o `en-GB`: solo cuenta la lengua.
    pub fn parse(tag: &str) -> Option<Lang> {
        let name = tag.split(['_', '-', '.', '@']).next()?;
        Self::ALL.into_iter().find(|l| l.id().eq_ignore_ascii_case(name))
    }
    /// Forma del plural para la cantidad `n`.
    pub(crate) fn plural(self, n: &str) -> &'static str {
        match self {
            Lang::Es | Lang::En => if n == "1" { "one" } else { "other" },
        }
    }
}

#[cfg(test)]
thread_local!(static FORCED: std::cell::Cell<Option<Lang>> = const { std::cell::Cell::new(None) });
/// Cambia el idioma mientras dura `f`, solo en este hilo: las pruebas corren en paralelo.
#[cfg(test)]
pub fn with<T>(l: Lang, f: impl FnOnce() -> T) -> T {
    let old = FORCED.replace(Some(l));
    let out = f();
    FORCED.set(old);
    out
}

pub fn current() -> Lang {
    #[cfg(test)]
    if let Some(l) = FORCED.get() {
        return l;
    }
    CHOSEN.get().copied().unwrap_or(Lang::Es)
}

static CHOSEN: OnceLock<Lang> = OnceLock::new();
/// Hasta que las dos interfaces estén traducidas, `auto` es español: así no se mezclan idiomas en pantalla.
const DETECT: bool = false;

/// Fija el idioma. `system`: las lenguas del sistema, por orden de preferencia. Solo cuenta la primera llamada, que debe
/// hacerse antes de pedir ningún texto; la configuración se lee aparte porque sus errores también se traducen.
pub fn start(system: &[String]) -> Lang {
    *CHOSEN.get_or_init(|| {
        let spanish = ["es".to_string()];
        let forced = std::env::var("ANTTERM_LANGUAGE").ok();
        let configured = std::fs::read_to_string(Config::default_path()).ok().and_then(|s| language_in(&s));
        choose(forced.as_deref(), configured, if DETECT { system } else { &spanish })
    })
}
/// Manda la variable, luego la configuración y luego el sistema. Si nada coincide, inglés.
pub fn choose(forced: Option<&str>, configured: Option<Lang>, system: &[String]) -> Lang {
    forced.and_then(Lang::from_id).or(configured).or_else(|| system.iter().find_map(|s| Lang::parse(s))).unwrap_or(Lang::En)
}
/// Las lenguas del sistema según las variables de entorno, como las interpreta gettext.
pub fn from_environment(var: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let var = |k| var(k).filter(|v| !v.is_empty());
    let Some(main) = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(var) else { return Vec::new() };
    if ["C", "POSIX"].contains(&main.split('.').next().unwrap_or_default()) {
        return Vec::new();
    }
    let preferred = var("LANGUAGE").unwrap_or_default();
    preferred.split(':').filter(|s| !s.is_empty()).map(String::from).chain([main]).collect()
}
