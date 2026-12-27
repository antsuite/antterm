//! Los textos de antTerm: un archivo por idioma en `rust/core/locales`, incluidos en el binario.
//! Se piden con `t!("clave")` o `t!("clave", nombre = valor)`.
use crate::lang::{self, Lang};
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::OnceLock;

pub type Entries = HashMap<String, String>;
pub type Vars<'a> = [(&'a str, &'a dyn Display)];

/// En el orden de `Lang::ALL`.
pub(crate) const SOURCES: [&str; 2] = [include_str!("../locales/es.txt"), include_str!("../locales/en.txt")];

struct Catalog {
    entries: Entries,
    /// Los textos ya listos, para los que no llevan variables.
    plain: Entries,
}
fn catalog(l: Lang) -> &'static Catalog {
    static ALL: OnceLock<[Catalog; 2]> = OnceLock::new();
    &ALL.get_or_init(|| {
        SOURCES.map(|s| {
            let entries = parse(s).unwrap_or_else(|e| panic!("catálogo de textos: {e}"));
            let plain = entries.iter().map(|(k, v)| (k.clone(), expand(v, &[]))).collect();
            Catalog { entries, plain }
        })
    })[l as usize]
}

/// Líneas `clave = texto`. El error dice la línea.
pub fn parse(source: &str) -> Result<Entries, String> {
    let mut out = Entries::new();
    for (i, line) in source.lines().enumerate().map(|(i, l)| (i + 1, l.trim())) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, text) = line.split_once(" = ").ok_or(format!("línea {i}: falta « = » o el texto"))?;
        if out.insert(key.trim().into(), text.trim().replace("\\n", "\n")).is_some() {
            return Err(format!("línea {i}: {key} está repetida"));
        }
    }
    Ok(out)
}

/// Sustituye `{nombre}` en una sola pasada: lo que traiga un valor no se vuelve a interpretar.
fn expand(text: &str, vars: &Vars) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            out.push_str(&rest[..1]);
            rest = &rest[2..];
            continue;
        }
        let end = rest.find('}').map_or(rest.len(), |e| e + 1);
        let name = rest[..end].trim_matches(['{', '}']);
        match vars.iter().find(|(n, _)| *n == name) {
            Some((_, v)) => out.push_str(&v.to_string()),
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..]
    }
    out + rest
}

/// `active` es el catálogo de `lang`; lo que le falte sale de `fallback`, en inglés, y si tampoco está, la propia clave.
pub fn render(lang: Lang, active: &Entries, fallback: &Entries, key: &str, vars: &Vars) -> String {
    let n = vars.iter().find(|(name, _)| *name == "n").map(|(_, v)| v.to_string());
    let find = |l: Lang, e: &Entries| {
        n.as_ref().and_then(|n| e.get(&format!("{key}.{}", l.plural(n)))).or_else(|| e.get(key)).map(|text| expand(text, vars))
    };
    find(lang, active).or_else(|| find(Lang::En, fallback)).unwrap_or_else(|| key.into())
}

pub fn text(key: &'static str) -> &'static str {
    let find = |l| catalog(l).plain.get(key);
    find(lang::current()).or_else(|| find(Lang::En)).map_or(key, |s| s)
}
pub fn fill(key: &str, vars: &Vars) -> String {
    let l = lang::current();
    render(l, &catalog(l).entries, &catalog(Lang::En).entries, key, vars)
}

/// Las palabras de más de tres letras, en minúsculas.
fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 3).map(str::to_lowercase)
}
/// La primera palabra de `text` que solo sale en los textos del otro idioma. Lo usan las pruebas para encontrar lo que quedó sin traducir.
pub fn foreign(text: &str, lang: Lang) -> Option<String> {
    static ALL: OnceLock<[HashSet<String>; 2]> = OnceLock::new();
    let all = ALL.get_or_init(|| Lang::ALL.map(|l| catalog(l).entries.values().flat_map(|v| words(v)).collect()));
    words(text).find(|w| !all[lang as usize].contains(w) && all.iter().any(|a| a.contains(w)))
}

/// Un texto del catálogo: `&'static str` sin variables, `String` con ellas. La variable `n` elige el plural.
#[macro_export]
macro_rules! t {
    ($key:literal) => { $crate::catalog::text($key) };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::catalog::fill($key, &[$((stringify!($name), &$value as &dyn std::fmt::Display)),+])
    };
}
