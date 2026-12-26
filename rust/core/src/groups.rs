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
