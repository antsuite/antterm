//! Histórico de pestañas. Pareja de Sources/TerminalCore/History.swift.
use crate::wire::{Reader, Writer};
use crate::{input, text, AntBuf, AntColors};
use antterm_core::history::{self, history_dir, Entry, Panes, SavedPane, Store};
use antterm_core::split::Axis;
use antterm_core::{snapshot, TabColor};

/// Preorden: hoja con su índice, o eje, proporción y sus dos ramas.
fn write_panes(w: &mut Writer, p: &Panes) {
    match p {
        Panes::One(i) => {
            w.bool(false);
            w.int(*i)
        }
        Panes::Split { axis, ratio, a, b } => {
            w.bool(true);
            w.bool(*axis == Axis::Horizontal);
            w.real(*ratio);
            write_panes(w, a);
            write_panes(w, b)
        }
    }
}
fn read_panes(r: &mut Reader) -> Panes {
    if !r.bool() {
        return Panes::One(r.size());
    }
    let axis = if r.bool() { Axis::Horizontal } else { Axis::Vertical };
    Panes::Split { axis, ratio: r.real(), a: read_panes(r).into(), b: read_panes(r).into() }
}
fn write_entry(w: &mut Writer, e: &Entry) {
    w.str(&e.id);
    w.str(&e.title);
    w.opt(e.name.as_ref(), |w, s| w.str(s));
    w.opt(e.color, |w, c| w.str(c.id()));
    w.bool(e.pinned);
    w.opt(e.tab_group.as_ref(), |w, s| w.str(s));
    write_panes(w, &e.layout);
    w.list(e.panes.iter(), |w, p| {
        w.opt(p.directory.as_ref(), |w, s| w.str(s));
        w.opt(p.command.as_ref(), |w, s| w.str(s))
    });
    w.int(e.updated);
    w.opt(e.closed, |w, t| w.int(t));
    w.str(&e.group);
    w.int(e.order);
    w.bool(e.by_app)
}
fn read_entry(r: &mut Reader) -> Entry {
    Entry {
        id: r.str(), title: r.str(), name: r.opt(Reader::str), color: r.opt(Reader::str).and_then(|c| TabColor::parse(&c)), pinned: r.bool(), tab_group: r.opt(Reader::str),
        layout: read_panes(r), panes: r.list(|r| SavedPane { directory: r.opt(Reader::str), command: r.opt(Reader::str) }),
        updated: r.int(), closed: r.opt(Reader::int), group: r.str(), order: r.size(), by_app: r.bool(),
    }
}

/// Hay algo guardado en la carpeta de siempre.
#[no_mangle]
pub extern "C" fn ant_history_exists() -> bool {
    history_dir().is_dir()
}
/// Carpeta; vacía, la de siempre.
#[no_mangle]
pub unsafe extern "C" fn ant_history_open(p: *const u8, n: usize, error: *mut AntBuf) -> *const Store {
    let dir = text(p, n);
    match Store::open(&if dir.is_empty() { history_dir() } else { dir.into() }) {
        Ok(s) => Box::into_raw(Box::new(s)),
        Err(e) => {
            error.write(Some(e).into());
            std::ptr::null()
        }
    }
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_free(s: *mut Store) {
    drop(Box::from_raw(s))
}
#[no_mangle]
pub extern "C" fn ant_history_new_id(s: &Store) -> AntBuf {
    s.new_id().into_bytes().into()
}
/// La entrada y el texto de cada panel; sin valor, no cambió.
#[no_mangle]
pub unsafe extern "C" fn ant_history_save(s: &Store, p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let e = read_entry(&mut r);
    s.save(&e, &r.list(|r| r.opt(Reader::str))).err().into()
}
#[no_mangle]
pub extern "C" fn ant_history_list(s: &Store, which: u8) -> AntBuf {
    let v = match which {
        0 => s.closed(),
        1 => s.last_group(),
        _ => s.last_session(),
    };
    let mut w = Writer::default();
    w.list(v.iter(), write_entry);
    w.0.into()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_get(s: &Store, id: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    w.opt(s.get(&text(id, n)).as_ref(), write_entry);
    w.0.into()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_reopenable(s: &Store, id: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    w.opt(s.reopenable(&text(id, n)).as_ref(), write_entry);
    w.0.into()
}
#[no_mangle]
pub extern "C" fn ant_history_touch(s: &Store) {
    s.touch()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_text(s: &Store, id: *const u8, n: usize, pane: usize) -> AntBuf {
    s.text(&text(id, n), pane).into()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_find(s: &Store, id: *const u8, n: usize, query: *const u8, m: usize) -> AntBuf {
    s.find(&text(id, n), &text(query, m)).into()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_delete(s: &Store, id: *const u8, n: usize) -> AntBuf {
    s.delete(&text(id, n)).err().into()
}
#[no_mangle]
pub extern "C" fn ant_history_clear(s: &Store) -> AntBuf {
    s.clear().err().into()
}
#[no_mangle]
pub extern "C" fn ant_history_prune(s: &Store, days: usize, megabytes: usize) {
    s.prune(history::unix_now(), days, (megabytes as u64) << 20)
}
#[no_mangle]
pub extern "C" fn ant_history_wait(bytes: usize) -> f64 {
    history::wait_before_save(bytes).as_secs_f64()
}
#[no_mangle]
pub unsafe extern "C" fn ant_history_runs(p: *const u8, n: usize, c: &AntColors, last_lines: usize) -> AntBuf {
    let mut w = Writer::default();
    w.list(snapshot::runs(&String::from_utf8_lossy(input(p, n)), &c.into(), last_lines).iter(), |w, r| {
        w.str(&r.text);
        w.int(r.fg);
        w.opt(r.bg, |w, c| w.int(c));
        w.int(r.flags)
    });
    w.0.into()
}
#[no_mangle]
pub extern "C" fn ant_history_label(kind: u8, t: i64) -> AntBuf {
    match kind {
        0 => history::day_label(t, history::unix_now()),
        1 => history::time_label(t),
        _ => history::note(t),
    }
    .into_bytes()
    .into()
}

use history::workspace;

#[no_mangle]
pub unsafe extern "C" fn ant_workspace_save(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let path = r.str();
    let windows = r.list(|r| workspace::Window {
        selected: r.size(),
        tabs: r.list(|r| workspace::Tab { active: r.size(), entry: read_entry(r) }),
    });
    workspace::save(path.as_ref(), &windows).err().into()
}

#[no_mangle]
pub unsafe extern "C" fn ant_workspace_load(p: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    match workspace::load(text(p, n).as_ref()) {
        Err(e) => w.str(&e),
        Ok(windows) => {
            w.str("");
            w.list(windows.iter(), |w, window| {
                w.int(window.selected);
                w.list(window.tabs.iter(), |w, tab| {
                    w.int(tab.active);
                    write_entry(w, &tab.entry)
                })
            })
        }
    }
    w.0.into()
}
