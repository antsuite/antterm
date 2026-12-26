//! Grupos de pestañas, sin interfaz: su orden, sus nombres y la marca que enseñan plegados.
use crate::notify::Mark;
use std::path::Path;

/// Lo que cuenta de una pestaña para su sitio. `group`: el nombre que le puso el usuario o la raíz del repositorio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub pinned: bool,
    pub group: Option<String>,
}
fn keys(s: &[Slot]) -> Vec<&str> {
    let mut v: Vec<&str> = Vec::new();
    for g in s.iter().filter_map(|s| s.group.as_deref()) {
        if !v.contains(&g) {
            v.push(g)
        }
    }
    v
}
fn ordered(s: &[Slot], keys: &[&str]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..s.len()).collect();
    // Estable: dentro de cada parte se conserva el orden.
    v.sort_by_key(|i| (s[*i].group.as_deref().map(|g| keys.iter().position(|k| *k == g)), !s[*i].pinned));
    v
}
/// Orden visible, como índices de los que hay: fijadas sueltas, sueltas y cada grupo, con sus fijadas primero.
pub fn arrange(s: &[Slot]) -> Vec<usize> {
    ordered(s, &keys(s))
}
/// Lleva `from` a `to`, contado sin ella, y a ese grupo.
pub fn drop_at(s: &[Slot], from: usize, to: usize, group: Option<&str>) -> Vec<usize> {
    if from >= s.len() {
        return arrange(s);
    }
    let mut order: Vec<usize> = (0..s.len()).filter(|i| *i != from).collect();
    order.insert(to.min(order.len()), from);
    let moved: Vec<Slot> = order.iter().map(|i| if *i == from { Slot { group: group.map(Into::into), ..s[from].clone() } } else { s[*i].clone() }).collect();
    arrange(&moved).into_iter().map(|i| order[i]).collect()
}
/// Lleva un grupo entero a su sitio entre los demás.
pub fn move_group(s: &[Slot], group: &str, to: usize) -> Vec<usize> {
    let mut k = keys(s);
    if let Some(at) = k.iter().position(|g| *g == group) {
        let g = k.remove(at);
        k.insert(to.min(k.len()), g)
    }
    ordered(s, &k)
}

/// El nombre de cada repositorio: su carpeta y, si se repite, lo que haga falta de las que la contienen.
pub fn labels(roots: &[String]) -> Vec<String> {
    let label = |root: &str, parents: usize| {
        let parts: Vec<_> = Path::new(root).iter().skip(1).map(|p| p.to_string_lossy()).collect();
        let Some((name, above)) = parts.split_last() else { return root.to_string() };
        let above = above[above.len().saturating_sub(parents)..].join("/");
        if above.is_empty() { name.to_string() } else { format!("{name} · {above}") }
    };
    let one = |r: &String| {
        let unique = |n: &usize| roots.iter().all(|o| o == r || label(o, *n) != label(r, *n));
        label(r, (0..Path::new(r).iter().count()).find(unique).unwrap_or(usize::MAX))
    };
    roots.iter().map(one).collect()
}
/// Lo más importante de lo que esconde un grupo plegado.
pub fn worst(marks: &[Mark]) -> Option<Mark> {
    [Mark::Failed, Mark::Asked, Mark::Done].into_iter().find(|m| marks.contains(m))
}

/// Una fila visible de la barra, a lo largo de ella. `tab`: None en la cabecera de un grupo.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub start: f64,
    pub end: f64,
    pub tab: Option<usize>,
    pub group: Option<String>,
}
/// Dónde cae una pestaña arrastrada.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// En ese sitio, contado sin ella, y en ese grupo. `line`: dónde se dibuja la marca.
    Between { to: usize, group: Option<String>, line: f64 },
    /// Sobre otra pestaña: las dos quedan juntas en un grupo.
    Onto(usize),
    /// Sobre la cabecera de un grupo.
    Into(String),
}
/// La fila bajo `p` y la parte de ella, de 0 a 1. Los huecos cuentan para la de antes.
fn under(rows: &[Row], p: f64) -> Option<(usize, f64)> {
    let i = rows.iter().rposition(|r| r.start <= p).unwrap_or(0);
    let r = rows.get(i)?;
    Some((i, ((p - r.start) / (r.end - r.start).max(1.0)).clamp(0.0, 1.0)))
}
/// Lo que pasaría al soltar en `p` la pestaña `from`. None: nada. `fixed`: los grupos los decide el repositorio y solo se ordena.
pub fn drop_target(s: &[Slot], rows: &[Row], from: usize, p: f64, fixed: bool) -> Option<Target> {
    let own = s.get(from)?.group.clone();
    let (i, part) = under(rows, p)?;
    let row = &rows[i];
    let first = |g: &Option<String>| s.iter().position(|s| s.group == *g).unwrap_or(s.len());
    let below = p >= rows.last()?.end;
    let (at, group) = if below && !(fixed && own.is_some() && own == row.group) {
        (s.len(), None)
    } else {
        match row.tab {
            Some(t) if t == from => return None,
            Some(t) if !fixed && (0.25..=0.75).contains(&part) && (row.group.is_none() || row.group != own) => return Some(Target::Onto(t)),
            Some(t) => (t + (part >= 0.5) as usize, row.group.clone()),
            None if part < 0.25 => {
                // El borde de arriba es el final de lo que hay antes.
                let before = i.checked_sub(1).map(|i| &rows[i]);
                let group = before.map_or(None, |b| if b.tab.is_some() { b.group.clone() } else { row.group.clone() });
                (first(&row.group), group)
            }
            None if part <= 0.75 && !fixed && row.group != own => return row.group.clone().map(Target::Into),
            None => (first(&row.group), row.group.clone()),
        }
    };
    if fixed && group != own {
        return None;
    }
    let to = at - (from < at) as usize;
    let order = drop_at(s, from, to, group.as_deref());
    if group == own && order.iter().copied().eq(0..order.len()) {
        return None;
    }
    // La marca va donde quedará de verdad: las fijadas y las sueltas tienen su sitio.
    let now = order.iter().position(|x| *x == from)?;
    let near = |n: Option<usize>| rows.iter().find(|r| r.group == group && r.tab.is_some() && r.tab == n.and_then(|n| order.get(n).copied()));
    let line = near(Some(now + 1)).map(|r| r.start)
        .or_else(|| near(now.checked_sub(1)).map(|r| r.end))
        .or_else(|| rows.iter().find(|r| r.tab.is_none() && r.group == group).map(|r| r.end))
        .unwrap_or(rows[0].start);
    Some(Target::Between { to, group, line })
}
/// Sitio de un grupo arrastrado entre los demás, y dónde se dibuja la marca. None: donde está.
pub fn group_target(rows: &[Row], group: &str, p: f64) -> Option<(usize, f64)> {
    let heads: Vec<&Row> = rows.iter().filter(|r| r.tab.is_none()).collect();
    let end = rows.last()?.end;
    let own = heads.iter().position(|r| r.group.as_deref() == Some(group))?;
    let blocks: Vec<(f64, f64)> = heads.iter().enumerate().map(|(i, r)| (r.start, heads.get(i + 1).map_or(end, |n| n.start))).collect();
    let to = blocks.iter().enumerate().filter(|(i, b)| *i != own && (b.0 + b.1) / 2.0 < p).count();
    let line = blocks.iter().enumerate().filter(|(i, _)| *i != own).nth(to).map_or(end, |(_, b)| b.0);
    (to != own).then_some((to, line))
}
