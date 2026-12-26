//! Rutas de archivo y editor. Pareja de Sources/TerminalCore/Places.swift.
use crate::wire::{Reader, Writer};
use crate::{input, point, AntBuf};
use antterm_core::places::errors;
use antterm_core::{editor, FilePlace, GridPoint, SearchMatch, Terminal};

fn write(w: &mut Writer, p: &FilePlace) {
    w.list(p.paths.iter(), |w, s| w.str(s));
    w.opt(p.line, |w, n| w.int(n));
    w.opt(p.column, |w, n| w.int(n));
    for g in [p.span.start, p.span.end] {
        w.int(g.line);
        w.int(g.col)
    }
    w.opt(p.directory.as_ref(), |w, s| w.str(s))
}
fn read(r: &mut Reader) -> FilePlace {
    FilePlace {
        paths: r.list(Reader::str), line: r.opt(Reader::size), column: r.opt(Reader::size),
        span: SearchMatch { start: GridPoint::new(r.size(), r.size()), end: GridPoint::new(r.size(), r.size()) },
        directory: r.opt(Reader::str),
    }
}
#[no_mangle]
pub extern "C" fn ant_term_place(t: &Terminal, line: i64, col: i64) -> AntBuf {
    let mut w = Writer::default();
    w.opt(t.place_at(point(line, col)), |w, p| write(w, &p));
    w.0.into()
}
#[no_mangle]
pub extern "C" fn ant_term_card_places(t: &Terminal, card: u32) -> AntBuf {
    let mut w = Writer::default();
    w.list(t.card_places(card).iter(), write);
    w.0.into()
}
/// `selected` negativo: ninguna. Devuelve -1 si no hay errores que recorrer.
#[no_mangle]
pub extern "C" fn ant_term_error_card(t: &Terminal, selected: i64) -> i64 {
    t.error_card(u32::try_from(selected).ok()).map_or(-1, i64::from)
}
/// Lugar y carpeta de reserva. Toca el disco.
#[no_mangle]
pub unsafe extern "C" fn ant_file_resolve(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (place, dir) = (read(&mut r), r.opt(Reader::str));
    place.resolve(dir.as_deref()).map(|f| f.to_string_lossy().into_owned()).into()
}
/// Lugares y carpeta de reserva: posición y archivo de los que valen. Toca el disco.
#[no_mangle]
pub unsafe extern "C" fn ant_file_errors(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (places, dir) = (r.list(read), r.opt(Reader::str));
    let mut w = Writer::default();
    w.list(errors(&places, dir.as_deref()).iter(), |w, (i, f)| {
        w.int(*i);
        w.str(&f.to_string_lossy())
    });
    w.0.into()
}
/// Editor, archivo, línea y columna. Devuelve 0 abierto, 1 y la orden que va en un panel, o 2 y el error. Puede tardar.
#[no_mangle]
pub unsafe extern "C" fn ant_editor_open(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (setting, file, line, column) = (r.str(), r.str(), r.opt(Reader::size), r.opt(Reader::size));
    let mut w = Writer::default();
    match editor::open(&setting, &file, line, column) {
        Ok(None) => w.int(0),
        Ok(Some(v)) => {
            w.int(1);
            w.list(v.iter(), |w, s| w.str(s))
        }
        Err(e) => {
            w.int(2);
            w.str(&e)
        }
    }
    w.0.into()
}
