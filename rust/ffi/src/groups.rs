//! Grupos de pestañas. Pareja de Sources/TerminalCore/Groups.swift.
use crate::wire::{Reader, Writer};
use crate::{input, text, AntBuf};
use antterm_core::config::split_weight;
use antterm_core::git::head;
use antterm_core::groups::{self, Slot};
use antterm_core::notify::Mark;
use antterm_core::tabs::{look, Look};
use std::path::Path;

fn slots(r: &mut Reader) -> Vec<Slot> {
    r.list(|r| Slot { pinned: r.bool(), group: r.opt(Reader::str) })
}
fn order(v: Vec<usize>) -> AntBuf {
    let mut w = Writer::default();
    w.list(v.into_iter(), |w, i| w.int(i));
    w.0.into()
}
#[no_mangle]
pub unsafe extern "C" fn ant_groups_arrange(p: *const u8, n: usize) -> AntBuf {
    order(groups::arrange(&slots(&mut Reader(input(p, n)))))
}
/// Pestañas, la que se mueve, su sitio y su grupo.
#[no_mangle]
pub unsafe extern "C" fn ant_groups_drop(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (s, from, to, group) = (slots(&mut r), r.size(), r.size(), r.opt(Reader::str));
    order(groups::drop_at(&s, from, to, group.as_deref()))
}
/// Pestañas, el grupo que se mueve y su sitio.
#[no_mangle]
pub unsafe extern "C" fn ant_groups_move(p: *const u8, n: usize) -> AntBuf {
    let mut r = Reader(input(p, n));
    let (s, group, to) = (slots(&mut r), r.str(), r.size());
    order(groups::move_group(&s, &group, to))
}
#[no_mangle]
pub unsafe extern "C" fn ant_groups_labels(p: *const u8, n: usize) -> AntBuf {
    let roots = Reader(input(p, n)).list(Reader::str);
    let mut w = Writer::default();
    w.list(groups::labels(&roots).iter(), |w, s| w.str(s));
    w.0.into()
}
/// Marcas por su número; 255, ninguna.
#[no_mangle]
pub unsafe extern "C" fn ant_groups_worst(p: *const u8, n: usize) -> u8 {
    let all = [Mark::Done, Mark::Failed, Mark::Asked];
    let marks: Vec<Mark> = input(p, n).iter().filter_map(|m| all.get(*m as usize).copied()).collect();
    groups::worst(&marks).map_or(255, |m| m as u8)
}
/// Repositorio y rama de una carpeta. Toca el disco.
#[no_mangle]
pub unsafe extern "C" fn ant_place(dir: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    w.opt(head::place(Path::new(text(dir, n).as_str())), |w, p| {
        w.str(&p.root);
        w.opt(p.branch, |w, b| w.str(&b))
    });
    w.0.into()
}
/// Familia y peso de «Fira Code Light».
#[no_mangle]
pub unsafe extern "C" fn ant_font_weight(p: *const u8, n: usize) -> AntBuf {
    let mut w = Writer::default();
    w.opt(split_weight(&text(p, n)), |w, (f, v)| {
        w.str(f);
        w.int(v)
    });
    w.0.into()
}
/// `color` negativo: sin color.
#[no_mangle]
pub extern "C" fn ant_tab_look(background: u32, color: i64, selected: bool) -> Look {
    look(background, u32::try_from(color).ok(), selected)
}
