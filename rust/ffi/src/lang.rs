//! Idioma y textos. Pareja de Sources/TerminalCore/Language.swift.
use crate::wire::Reader;
use crate::{input, AntBuf};
use antterm_core::{catalog, lang};
use std::fmt::Display;

/// Las lenguas del sistema, por orden de preferencia. Devuelve la elegida.
#[no_mangle]
pub unsafe extern "C" fn ant_language_start(p: *const u8, n: usize) -> AntBuf {
    let system = Reader(input(p, n)).list(Reader::str);
    lang::start(&system).id().as_bytes().to_vec().into()
}
/// Clave y parejas de nombre y valor.
#[no_mangle]
pub unsafe extern "C" fn ant_text(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (key, vars) = (r.str(), r.list(|r| (r.str(), r.str())));
    let vars: Vec<(&str, &dyn Display)> = vars.iter().map(|(name, value)| (name.as_str(), value as &dyn Display)).collect();
    catalog::fill(&key, &vars).into_bytes().into()
}

#[no_mangle]
pub unsafe extern "C" fn ant_palette(p: *const u8, n: usize, pinned: bool) -> AntBuf {
    let actions = antterm_core::palette::commands(&crate::text(p, n), pinned);
    let mut w = crate::wire::Writer::default();
    w.list(actions.into_iter(), |w, (id, title)| {
        w.str(id);
        w.str(title)
    });
    w.0.into()
}

#[no_mangle]
pub extern "C" fn ant_check_updates(automatic: bool) -> AntBuf {
    antterm_core::updates::check(automatic).into()
}
