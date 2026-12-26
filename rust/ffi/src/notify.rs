//! Avisos. Pareja de Sources/TerminalCore/Notice.swift.
use crate::wire::{Reader, Writer};
use crate::{input, AntBuf};
use antterm_core::notify::{asked, finished, Finished, Notice, Pace};
use std::time::Instant;

pub(crate) fn write_finished(e: &Finished) -> Vec<u8> {
    let mut w = Writer::default();
    w.opt(e.command.as_ref(), |w, s| w.str(s));
    w.str(&e.directory);
    w.opt(e.status, |w, n| w.int(n));
    w.int(e.seconds);
    w.0
}
pub(crate) fn write_request(title: Option<String>, body: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.opt(title, |w, s| w.str(&s));
    w.str(body);
    w.0
}
fn write_notice(n: Option<Notice>) -> AntBuf {
    let mut w = Writer::default();
    w.opt(n, |w, n| {
        w.str(&n.title);
        w.str(&n.body);
        w.int(n.mark as usize)
    });
    w.0.into()
}
/// Lo que escribe `write_finished`, el nombre de la pestaña y los segundos desde los que se avisa.
#[no_mangle]
pub unsafe extern "C" fn ant_notice_finished(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let e = Finished { command: r.opt(Reader::str), directory: r.str(), status: r.opt(|r| r.int() as i32), seconds: r.size() as u64 };
    let tab = r.opt(Reader::str);
    write_notice(finished(&e, tab.as_deref(), r.opt(Reader::size)))
}
/// Título, texto y nombre de la pestaña.
#[no_mangle]
pub unsafe extern "C" fn ant_notice_asked(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (title, body, tab) = (r.opt(Reader::str), r.str(), r.str());
    write_notice(Some(asked(title.as_deref(), &body, &tab)))
}
#[no_mangle]
pub extern "C" fn ant_pace_new() -> *mut Pace {
    Box::into_raw(Box::default())
}
#[no_mangle]
pub unsafe extern "C" fn ant_pace_free(p: *mut Pace) {
    drop(Box::from_raw(p))
}
/// Segundos que faltan; cero, ya.
#[no_mangle]
pub extern "C" fn ant_pace_hold(p: &mut Pace) -> f64 {
    p.hold(Instant::now()).as_secs_f64()
}
