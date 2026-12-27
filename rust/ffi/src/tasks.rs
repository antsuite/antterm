//! Tareas del proyecto. Pareja de Sources/TerminalCore/Tasks.swift.
use crate::wire::{Reader, Writer};
use crate::{arc, input, text, AntBuf};
use antterm_core::tasks::{self, Task};
use antterm_core::Session;
use std::path::Path;

/// Las de una carpeta. Toca el disco.
#[no_mangle]
pub unsafe extern "C" fn ant_tasks_find(dir: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    w.list(tasks::find(Path::new(&text(dir, n))).into_iter(), |w, t| {
        for s in [&t.id, &t.name, &t.detail, &t.source, &t.command] {
            w.str(s)
        }
        w.bool(t.needs_args)
    });
    w.0.into()
}
/// Tareas, lo buscado y las recientes. Devuelve los índices, en orden.
#[no_mangle]
pub unsafe extern "C" fn ant_tasks_matching(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let all = r.list(|r| Task { id: r.str(), name: r.str(), detail: r.str(), source: r.str(), command: r.str(), needs_args: r.bool() });
    let (query, recent) = (r.str(), r.list(Reader::str));
    let mut w = Writer::default();
    w.list(tasks::matching(&all, &query, &recent).into_iter(), |w, i| w.int(i));
    w.0.into()
}
/// Si el prompt está vacío. Devuelve si lo escribió.
#[no_mangle]
pub unsafe extern "C" fn ant_session_run_here(s: &Session, command: *const u8, n: usize, run: bool) -> bool {
    s.run_here(&text(command, n), run)
}
#[no_mangle]
pub unsafe extern "C" fn ant_session_run_when_ready(s: *const Session, command: *const u8, n: usize, run: bool, directory: *const u8, m: usize) {
    arc(s).run_when_ready(text(command, n), run, &text(directory, m))
}
