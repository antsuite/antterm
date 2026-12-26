use super::tabs::Dir;
use crate::groups::*;
use crate::notify::Mark;

/// `*` fijada y, detrás, su grupo: «*a», «b», «» (suelta), «*» (fijada suelta).
fn slots(s: &[&str]) -> Vec<Slot> {
    s.iter().map(|s| Slot { pinned: s.starts_with('*'), group: Some(s.trim_start_matches('*').to_string()).filter(|g| !g.is_empty()) }).collect()
}
fn apply(s: &[Slot], order: &[usize]) -> Vec<Slot> {
    order.iter().map(|i| s[*i].clone()).collect()
}

#[test]
fn groups_stay_together() {
    let s = slots(&["b", "", "a", "b", "*", "*a", "a"]);
    let order = arrange(&s);
    assert_eq!(order, [4, 1, 0, 3, 5, 2, 6]);
    assert_eq!(arrange(&apply(&s, &order)), [0, 1, 2, 3, 4, 5, 6]);
    assert!(arrange(&[]).is_empty());
}
#[test]
fn dropping_changes_group_and_order() {
    let s = slots(&["*", "", "a", "a", "b"]);
    assert_eq!(drop_at(&s, 1, 2, Some("a")), [0, 2, 1, 3, 4]); // suelta que entra en medio de `a`
    assert_eq!(drop_at(&s, 3, 1, None), [0, 3, 1, 2, 4]); // de `a` a suelta
    assert_eq!(drop_at(&s, 2, 3, Some("a")), [0, 1, 3, 2, 4]); // dentro de su grupo
    assert_eq!(drop_at(&s, 0, 4, None), [0, 1, 2, 3, 4]); // una fijada no sale de las primeras
    assert_eq!(drop_at(&s, 4, 1, Some("nuevo")), [0, 1, 4, 2, 3]);
    assert_eq!(drop_at(&s, 9, 9, None), [0, 1, 2, 3, 4]);
    // La única de su grupo lo lleva consigo.
    assert_eq!(drop_at(&slots(&["a", "b", "c"]), 0, 2, Some("a")), [1, 2, 0]);
}
#[test]
fn a_group_moves_whole() {
    let s = slots(&["", "a", "a", "b", "c"]);
    assert_eq!(move_group(&s, "a", 2), [0, 3, 4, 1, 2]);
    assert_eq!(move_group(&s, "c", 0), [0, 4, 1, 2, 3]);
    assert_eq!(move_group(&s, "a", 99), [0, 3, 4, 1, 2]);
    assert_eq!(move_group(&s, "x", 0), [0, 1, 2, 3, 4]);
}
#[test]
fn repeated_names_say_where() {
    let l = |v: &[&str]| labels(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(l(&["/x/waggi", "/y/hormiga"]), ["waggi", "hormiga"]);
    assert_eq!(l(&["/x/waggi/api", "/x/otro/api", "/x/web"]), ["api · waggi", "api · otro", "web"]);
    assert_eq!(l(&["/x/a/api", "/y/a/api", "/z/api"]), ["api · x/a", "api · y/a", "api · z"]);
    assert_eq!(l(&["/api", "/x/api"]), ["api", "api · x"]);
    assert_eq!(l(&["/x/api", "/x/api", "/"]), ["api", "api", "/"]);
}
#[test]
fn worst_mark_wins() {
    use Mark::*;
    assert_eq!(worst(&[Done, Asked, Failed, Done]), Some(Failed));
    assert_eq!(worst(&[Done, Asked]), Some(Asked));
    assert_eq!((worst(&[Done]), worst(&[])), (Some(Done), None));
}
#[test]
fn old_pinned_files_still_load() {
    use crate::tabs::{load, save, SavedTab, TabColor};
    let d = Dir::new();
    let p = d.0.join("tabs");
    std::fs::write(&p, "red\tuno\t/a\nmal\n\tdos\t/b\tab-1\n\ttres\t/c\t\tWaggi\tfolded\n\tx\t/d\t\tg\tfolded\tde más\n").unwrap();
    let t = load(&p);
    assert_eq!(t.iter().map(|t| t.name.as_deref().unwrap()).collect::<Vec<_>>(), ["uno", "dos", "tres"]);
    assert_eq!((t[0].color, t[1].history.as_deref(), t[1].group.as_deref()), (Some(TabColor::Red), Some("ab-1"), None));
    assert_eq!((t[2].history.as_deref(), t[2].group.as_deref(), t[2].folded), (None, Some("Waggi"), true));
    let odd = vec![
        SavedTab { group: Some("a\tb\\".into()), folded: true, ..Default::default() },
        SavedTab { group: Some("c".into()), history: Some("ab-2".into()), ..Default::default() },
    ];
    save(&p, &odd).unwrap();
    assert_eq!(load(&p), odd);
}
#[test]
fn config_tab_groups() {
    use crate::Config;
    assert_eq!(Config::default().tab_groups, "manual");
    let c = Config::parse("tab-groups = repository\nkeybind = f5=new_tab_group\nkeybind = f6=ungroup_tab\nkeybind = f7=toggle_tab_group\nkeybind = f8=tab_groups:manual");
    assert!(c.errors.is_empty() && c.tab_groups == "repository", "{:?}", c.errors);
    assert_eq!(Config::parse("tab-groups = carpeta").errors.len(), 1);
}
#[test]
fn weights_are_not_families() {
    use crate::config::split_weight;
    let w = |s: &str| split_weight(s).map(|(f, w)| (f.to_string(), w));
    for (name, family, weight) in [
        ("Fira Code Light", "Fira Code", 300), ("X Thin", "X", 100), ("X ExtraLight", "X", 200), ("X Extra Light", "X", 200), ("X medium", "X", 500), ("X Semi Bold", "X", 600),
        ("X SemiBold", "X", 600), ("X Bold", "X", 700), ("X Extra-Bold", "X", 800), ("X Black", "X", 900), ("FiraCode Nerd Font Retina", "FiraCode Nerd Font", 450), ("X Regular", "X", 400),
    ] {
        assert_eq!(w(name), Some((family.into(), weight)), "{name}")
    }
    assert_eq!((w("Menlo"), w("Light"), w("Fira Code"), w(""), w("Highlight")), (None, None, None, None, None));
}
#[test]
fn tinted_tabs_stay_readable() {
    use crate::tabs::{contrast, look, TabColor};
    assert!((contrast(0, 0xFF_FFFF) - 21.0).abs() < 0.01 && contrast(0x123456, 0x123456) == 1.0);
    for name in ["ant-dark", "ant-light"] {
        let t = crate::Config::parse(&format!("theme = {name}")).theme(true);
        let bg = t.colors.background;
        for c in std::iter::once(None).chain(TabColor::ALL.iter().map(|c| Some(c.rgb(&t)))) {
            for selected in [false, true] {
                let l = look(bg, c, selected);
                assert!(contrast(l.fill, l.text) >= 4.5 && contrast(l.fill, l.detail) >= 4.5, "{name} {c:x?} {selected}: {l:x?}")
            }
            assert_ne!(look(bg, c, true).fill, look(bg, c, false).fill)
        }
        assert_ne!(look(bg, Some(0xFF0000), false).fill, look(bg, None, false).fill)
    }
}
#[test]
fn a_dragged_tab_says_where_it_lands() {
    use crate::groups::{drop_target, group_target, Row, Target};
    // x, y sueltas; A plegado con a (escondida); B con b y c. Filas de 40 y cabeceras de 20.
    let g = |s: &str| Some(s.to_string());
    let slot = |group: Option<String>| Slot { pinned: false, group };
    let s = [slot(None), slot(None), slot(g("A")), slot(g("B")), slot(g("B"))];
    let row = |start: f64, n: f64, tab: Option<usize>, group: Option<String>| Row { start, end: start + n, tab, group };
    let rows = [row(0.0, 40.0, Some(0), None), row(40.0, 40.0, Some(1), None), row(80.0, 20.0, None, g("A")), row(100.0, 20.0, None, g("B")), row(120.0, 40.0, Some(3), g("B")), row(160.0, 40.0, Some(4), g("B"))];
    let at = |from, p| drop_target(&s, &rows, from, p, false);
    let between = |to, group, line| Some(Target::Between { to, group, line });
    // En el centro, juntas; en los bordes, orden.
    assert_eq!(at(0, 60.0), Some(Target::Onto(1)));
    assert_eq!(at(1, 5.0), between(0, None, 0.0));
    assert_eq!(at(0, 75.0), between(1, None, 80.0));
    assert_eq!((at(0, 20.0), at(0, 45.0), at(1, 38.0)), (None, None, None));
    // A un grupo, por su cabecera o por una de las suyas; aunque esté plegado.
    assert_eq!(at(0, 90.0), Some(Target::Into("A".into())));
    assert_eq!(at(0, 98.0), between(1, g("A"), 100.0));
    assert_eq!(at(0, 140.0), Some(Target::Onto(3)));
    assert_eq!(at(0, 159.0), between(3, g("B"), 160.0));
    // Dentro del suyo, solo orden.
    assert_eq!(at(3, 175.0), None);
    assert_eq!(at(3, 185.0), between(4, g("B"), 200.0));
    // Fuera: debajo de todo o encima de la primera cabecera. La marca, donde quedará.
    assert_eq!(at(3, 500.0), between(4, None, 80.0));
    assert_eq!(at(3, 82.0), between(2, None, 80.0));
    assert_eq!(at(0, 101.0), between(2, g("B"), 120.0));
    assert_eq!(drop_target(&[slot(g("A"))], &[row(0.0, 20.0, None, g("A")), row(20.0, 40.0, Some(0), g("A"))], 0, 1.0, false), between(0, None, 0.0));
    // Por repositorio, cada una en el suyo.
    let fixed = |from, p| drop_target(&s, &rows, from, p, true);
    assert_eq!((fixed(0, 140.0), fixed(0, 90.0), fixed(3, 20.0)), (None, None, None));
    assert_eq!(fixed(0, 65.0), between(1, None, 80.0));
    assert_eq!(fixed(3, 500.0), between(4, g("B"), 200.0));
    // Nada que se salga de la lista.
    assert_eq!((at(9, 10.0), drop_target(&s, &[], 0, 10.0, false), at(1, -50.0)), (None, None, between(0, None, 0.0)));
    // Grupos enteros.
    assert_eq!((group_target(&rows, "A", 90.0), group_target(&rows, "A", 170.0), group_target(&rows, "B", 85.0)), (None, Some((1, 200.0)), Some((0, 80.0))));
    assert_eq!(group_target(&rows, "no", 85.0), None);
}
