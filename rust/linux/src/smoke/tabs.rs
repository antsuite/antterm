//! Pestañas: orden, nombre, color, posición y las fijadas que vuelven.
use super::*;
use crate::window::Window;
use antterm_core::tabs::{load, state_path};
use std::os::unix::fs::PermissionsExt;

fn saved() -> Vec<Option<String>> {
    load(&state_path()).into_iter().map(|t| t.name).collect()
}
fn names(w: &Window) -> Vec<Option<String>> {
    w.tabs.borrow().iter().map(|t| t.name.borrow().clone()).collect()
}
fn list(n: &[&str]) -> Vec<Option<String>> {
    n.iter().map(|s| (!s.is_empty()).then(|| s.to_string())).collect()
}
impl Test {
    fn win(&self) -> Rc<Window> {
        self.app.current().expect("sin ventana")
    }
    /// Abre una pestaña y espera a su shell.
    async fn open(&self, name: &str) -> Rc<Tab> {
        let old = self.view();
        self.app.perform("new_tab");
        self.until(&format!("abre «{name}»"), || self.view() != old && self.view().session().with(|t| t.cursor_x() > 0)).await;
        self.win().rename(&self.tab(), name);
        self.tab()
    }
    async fn to(&self, x: &Rc<Tab>) {
        self.win().select(x);
        self.until("elige la pestaña", || Rc::ptr_eq(&self.tab(), x) && self.focused()).await
    }
    fn focused(&self) -> bool {
        self.view().is_focus() // la ventana virtual puede no estar activa
    }
    /// Color de un punto de la ventana.
    fn pixel(&self, x: f32, y: f32) -> u32 {
        let w = self.win().win.clone();
        let (p, s) = (gtk::WidgetPaintable::new(Some(&w)), gtk::Snapshot::new());
        p.snapshot(&s, w.width() as f64, w.height() as f64);
        let Some(t) = s.to_node().and_then(|n| Some(w.native()?.renderer()?.render_texture(n, Some(&graphene::Rect::new(x.floor(), y.floor(), 1.0, 1.0))))) else { return 0 };
        let mut b = [0u8; 4];
        t.download(&mut b, 4);
        u32::from_le_bytes(b) & 0xFFFFFF
    }
}

pub async fn tabs(t: &Test) {
    let w = t.win();
    // Lo que quede de las partes anteriores.
    while w.tabs.borrow().len() > 1 {
        let other = w.tabs.borrow().iter().find(|x| !Rc::ptr_eq(x, &t.tab())).cloned().unwrap();
        w.remove(&other)
    }
    let o = t.tab();
    let config = Config::default_path();
    let text = || std::fs::read_to_string(&config).unwrap_or_default();
    let before = (*t.app.config()).clone();
    t.check("arriba y con una pestaña no hay barra", !w.bar.root.is_visible());
    t.app.perform("tab_color:red");
    t.check("con color sí", w.bar.root.is_visible());
    t.app.perform("tab_color:none");
    t.check("y sin él se va", !w.bar.root.is_visible());

    let a = t.open("a").await;
    t.app.perform("toggle_tab_pin");
    t.check("fijar la lleva al principio", Rc::ptr_eq(&w.tabs.borrow()[0], &a) && a.pinned.get());
    let b = t.open("b").await;
    t.check("la nueva va detrás de las fijadas", names(&w) == list(&["a", "b", ""]));
    t.check("una fijada queda guardada", saved() == list(&["a"]));

    // Oculta pero viva
    b.name.replace(None);
    t.view().send_text("sleep 0.5; cd /usr/share; echo OCUL''TA\r");
    t.to(&o).await;
    t.until("una pestaña oculta sigue trabajando", || b.active().session().with(|t| t.screen_text().contains("OCULTA")) && b.title().contains("/usr/share")).await;
    t.to(&a).await;
    t.view().send_text("cd /usr/share\r");
    t.until("la carpeta de la fijada se recuerda", || load(&state_path()).first().is_some_and(|s| s.directory.as_deref() == Some("/usr/share"))).await;

    for p in ["left", "right", "top"] {
        t.app.perform(&format!("tab_position:{p}"));
        let at = |p: &str| {
            let (Some(b), Some(v)) = (w.bar.root.compute_bounds(&w.win), a.root.compute_bounds(&w.win)) else { return false };
            let fits = b.width() > 100.0 && b.height() > 20.0 && v.width() > 100.0;
            fits && match p {
                "left" => b.x() + b.width() <= v.x(),
                "right" => v.x() + v.width() <= b.x(),
                _ => b.y() + b.height() <= v.y(),
            }
        };
        t.until(&format!("posición {p}"), || at(p)).await;
        t.check("queda en la configuración", text().contains(&format!("\ntab-position = {p}\n")) && text().contains("# font-family") && text().starts_with("# Configuración de antTerm."));
        t.until("y el foco sigue en el terminal", || t.focused()).await
    }
    // El usuario del contenedor es root: por eso cuenta el permiso y no si se puede escribir.
    let lock = |m| std::fs::set_permissions(&config, std::fs::Permissions::from_mode(m)).unwrap();
    lock(0o444);
    t.app.perform("tab_position:left");
    t.check("de solo lectura: cambia igualmente y no se toca", t.app.config().tab_position == "left" && Config::load().tab_position == "top");
    lock(0o644);

    // Nombre
    t.to(&b).await;
    let screen = t.view().session().with(|t| t.screen_text());
    w.bar.pressed(&b, 1);
    w.bar.pressed(&b, 2);
    let entry = w.bar.entry();
    t.check("doble clic edita el nombre", entry.is_some());
    let e = entry.unwrap();
    e.set_text("servidor");
    e.emit_activate();
    t.until("Intro lo guarda", || b.name.borrow().as_deref() == Some("servidor") && w.win.title().as_deref() == Some("servidor") && w.bar.entry().is_none()).await;
    t.until("y vuelve el foco", || t.focused()).await;
    t.check("sin que el shell reciba nada", t.view().session().with(|t| t.screen_text()) == screen);
    t.app.perform("rename_tab");
    w.bar.entry().unwrap().set_text("otro");
    w.bar.end_rename(false);
    t.check("cancelar lo deja como estaba", b.name.borrow().as_deref() == Some("servidor"));
    t.app.perform("rename_tab");
    w.bar.entry().unwrap().set_text("  ");
    w.bar.end_rename(true);
    t.check("vacío recupera el automático", b.name.borrow().is_none() && b.title().contains("/usr/share"));
    t.app.perform("rename_tab");
    w.bar.entry().unwrap().set_text("al salir");
    w.bar.pressed(&a, 1);
    t.until("elegir otra guarda el nombre", || b.name.borrow().as_deref() == Some("al salir") && Rc::ptr_eq(&t.tab(), &a)).await;
    let gone = t.open("x").await;
    t.app.perform("rename_tab");
    w.remove(&gone);
    t.check("cerrar mientras se edita", w.tabs.borrow().len() == 3 && w.bar.entry().is_none());
    let (gone, n) = (t.open("y").await, w.tabs.borrow().len());
    gone.active().send_text("sleep 0.6; exit\r");
    t.to(&a).await;
    t.app.perform("rename_tab");
    let e = w.bar.entry().unwrap();
    e.set_text("a medias");
    t.until("otra pestaña termina mientras se edita", || w.tabs.borrow().len() == n - 1).await;
    glib::timeout_future(Duration::from_millis(200)).await;
    let inside = gtk::prelude::GtkWindowExt::focus(&w.win).is_some_and(|f| f.is_ancestor(&e));
    t.check("y no quita el foco al nombre", w.bar.entry().as_ref() == Some(&e) && inside);
    w.bar.end_rename(false);

    // Arrastrar
    w.rename(&o, "o");
    w.rename(&b, "b");
    glib::timeout_future(Duration::from_millis(150)).await;
    w.bar.drag(&o, 20.0, 1.0);
    w.bar.drag_ended();
    t.check("arrastrar no entra en las fijadas", names(&w) == list(&["a", "o", "b"]));
    glib::timeout_future(Duration::from_millis(150)).await;
    w.bar.drag(&o, 20.0, 5000.0);
    w.bar.drag_ended();
    t.check("y al final sí llega", names(&w) == list(&["a", "b", "o"]));

    // Color
    t.to(&a).await;
    w.set_color(&a, TabColor::parse("red"));
    w.set_color(&b, TabColor::parse("blue"));
    w.set_pinned(&o, true);
    glib::timeout_future(Duration::from_millis(250)).await;
    let strip = || w.bar.spot(&a, &w.win).map_or(0, |(r, _)| t.pixel(r.x() + 9.0, r.y() + 4.0));
    let red = strip();
    let tint = antterm_core::tabs::look(before.theme(ui::is_dark()).colors.background, Some(0xF07178), true).fill;
    t.check(&format!("teñida del color del tema ({red:06x}, {tint:06x})"), [16, 8, 0].iter().all(|s| (red >> s & 0xFF).abs_diff(tint >> s & 0xFF) < 4));
    t.shot("pestanas-izquierda").await;
    t.app.perform("tab_position:right");
    t.shot("pestanas-derecha").await;
    t.app.perform("tab_position:top");
    t.shot("pestanas-arriba").await;
    t.app.reload(Config::parse("theme = ant-light\ntab-position = left\ncommand-cards = false"));
    t.shot("pestanas-claro").await;
    t.app.reload(before.clone());
    t.app.perform("tab_position:left");
    t.app.perform("tab_color:none");
    glib::timeout_future(Duration::from_millis(250)).await;
    t.check("sin color no se tiñe", strip() != red);

    // Cerrar una fijada pregunta. La prueba responde que sí.
    ui::ASKED.with_borrow_mut(|a| a.clear());
    t.app.perform("close_surface");
    t.check("cerrar una fijada pregunta", ui::ASKED.with_borrow(|a| a == "¿Cerrar la pestaña fijada «a»?"));
    t.check("y se olvida", saved() == list(&["o"]) && w.tabs.borrow().len() == 2);
    w.set_pinned(&o, false);
    t.check("al soltarla, también", saved().is_empty());

    // Dos ventanas con fijadas; cerrar una no las pierde
    t.to(&b).await;
    w.set_pinned(&b, true);
    t.app.perform("new_window");
    t.until("otra ventana", || t.app.windows.borrow().len() == 2).await;
    let w2 = t.app.windows.borrow()[1].clone();
    let c = w2.current().unwrap();
    w2.rename(&c, "c");
    w2.set_color(&c, TabColor::parse("green"));
    w2.set_pinned(&c, true);
    t.check("se guardan las de todas", saved() == list(&["b", "c"]));
    w2.force_close();
    t.until("se cierra", || t.app.windows.borrow().len() == 1).await;
    w.rename(&b, "b2");
    t.check("cerrar una ventana no las olvida", saved() == list(&["c", "b2"]));

    // Sin ventanas GTK termina la app: se sujeta para abrir otra, como al volver a arrancar.
    let hold = t.app.gtk.hold();
    t.view().send_text("mkdir ~/borrada; cd ~/borrada\r");
    t.until("carpeta que se borrará", || load(&state_path()).iter().any(|s| s.directory.as_deref().is_some_and(|d| d.ends_with("/borrada")))).await;
    w.force_close();
    t.until("sin ventanas siguen guardadas", || t.app.windows.borrow().is_empty() && saved().len() == 2).await;
    std::fs::remove_dir(home().join("borrada")).unwrap();
    t.app.perform("new_window");
    let w = t.win();
    t.check("vuelven, con una normal activa", names(&w) == list(&["c", "b2", ""]) && !t.tab().pinned.get() && t.tab().name.borrow().is_none());
    let (c, b) = (w.tabs.borrow()[0].clone(), w.tabs.borrow()[1].clone());
    t.check("con su color", c.color.get() == TabColor::parse("green") && c.pinned.get() && b.pinned.get());
    t.until("la ventana se dibuja", || t.view().is_mapped() && t.view().width() > 200).await;
    t.to(&b).await;
    t.until("si la carpeta no existe, en la personal", || t.view().session().working_directory().is_some_and(|d| d == home().to_string_lossy())).await;
    t.until("su shell está listo", || t.view().session().with(|t| t.cursor_x() > 0)).await;
    let folder = |end: &str| load(&state_path()).iter().any(|s| s.name.as_deref() == Some("b2") && s.directory.as_deref().is_some_and(|d| d.ends_with(end)));
    w.set_color(&b, TabColor::parse("blue"));
    t.check("pero se recuerda la suya, por si vuelve", folder("/borrada"));
    t.view().send_text("cd /usr/share\r");
    t.until("hasta que se va a otra", || folder("/usr/share")).await;
    t.view().send_text("exit\r");
    t.until("exit en una fijada la olvida", || saved() == list(&["c"]) && w.tabs.borrow().len() == 2).await;
    w.remove(&c);
    t.check("no queda ninguna", saved().is_empty());
    drop(hold);
    t.app.perform("tab_position:top");
    t.app.reload(before);
    t.until("como al principio", || !w.bar.root.is_visible() && t.focused()).await
}

pub async fn groups(t: &Test) {
    let w = t.win();
    while w.tabs.borrow().len() > 1 {
        let other = w.tabs.borrow().iter().find(|x| !Rc::ptr_eq(x, &t.tab())).cloned().unwrap();
        w.remove(&other)
    }
    let before = (*t.app.config()).clone();
    let config = || std::fs::read_to_string(Config::default_path()).unwrap_or_default();
    let keys = |w: &Window| w.groups().into_iter().map(|g| g.key).collect::<Vec<_>>();
    let settle = || glib::timeout_future(Duration::from_millis(200));
    let repo = |name: &str, branch: &str| {
        let d = home().join(name).join(".git");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap()
    };
    repo("gr/api", "main");
    repo("gr/web", "feature/barra");
    t.app.perform("tab_position:left");
    let x = t.tab();
    t.view().send_text("cd /usr/share\r");
    w.rename(&x, "x");
    let open_at = async |name: &str, dir: &str| {
        let tab = t.open(name).await;
        t.view().send_text(&format!("cd ~/{dir}\r"));
        let end = format!("/{dir}");
        t.until(&format!("{name} en {dir}"), || tab.active().session().working_directory().is_some_and(|d| d.ends_with(&end))).await;
        tab
    };
    let a = open_at("a", "gr/api").await;
    let b = open_at("b", "gr/web").await;
    let c = open_at("c", "gr/api").await;

    // Rama
    t.until("la rama de cada pestaña, también ocultas", || a.detail() == ("main".into(), true) && b.detail() == ("feature/barra".into(), true)).await;
    t.until("sin repositorio, la carpeta", || x.detail() == ("/usr/share".into(), false)).await;
    settle().await;
    t.check("cada fila tiene dos líneas", w.bar.spot(&a, &w.win).is_some_and(|(r, _)| (40.0..=46.0).contains(&r.height())));
    repo("gr/api", "otra");
    a.refresh_place();
    c.refresh_place();
    t.until("cambia al cambiar de rama", || a.detail().0 == "otra" && c.detail().0 == "otra").await;
    let real = t.app.find_place.borrow().clone();
    let (calls, gate) = (std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let (n, g, others) = (calls.clone(), gate.clone(), real.clone());
    t.app.find_place.replace(std::sync::Arc::new(move |d| {
        if !d.ends_with("/gr/web") {
            return others(d);
        }
        n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        while !g.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20))
        }
        None
    }));
    for _ in 0..5 {
        b.refresh_place();
        glib::timeout_future(Duration::from_millis(250)).await
    }
    t.check("con el disco colgado, una lectura y lo último que se supo", calls.load(std::sync::atomic::Ordering::SeqCst) == 1 && b.detail().0 == "feature/barra");
    t.app.find_place.replace(real);
    gate.store(true, std::sync::atomic::Ordering::SeqCst);
    glib::timeout_future(Duration::from_millis(900)).await;
    t.check("y se recupera", b.detail().0 == "feature/barra");

    // A mano
    t.check("sin grupos no hay cabeceras", w.groups().is_empty());
    t.to(&a).await;
    t.app.perform("new_tab_group");
    t.check("nuevo grupo pide su nombre", w.bar.renaming_group().as_deref() == Some("Grupo"));
    w.bar.entry().unwrap().set_text(" api\tuno ");
    w.bar.end_rename(true);
    t.check("y lo toma limpio", keys(&w) == ["api uno"]);
    t.until("con el foco en el terminal", || t.focused()).await;
    w.rename_group("api uno", "api");
    w.set_group(&b, Some("api"));
    t.check("orden: sueltas y luego grupos", names(&w) == list(&["x", "c", "a", "b"]));
    let n = t.open("n").await;
    t.check("la nueva nace en el grupo de la actual", n.group.borrow().as_deref() == Some("api"));
    w.remove(&n);
    w.set_pinned(&b, true);
    t.check("fijada dentro del grupo va primero", names(&w) == list(&["x", "c", "b", "a"]));
    t.check("y se guarda con él", load(&state_path()).first().is_some_and(|s| s.group.as_deref() == Some("api") && !s.folded));

    // Plegar
    t.to(&x).await;
    w.bar.clicked_group("api", 1);
    settle().await;
    t.check("clic pliega", w.groups()[0].folded && w.groups()[0].count == 2 && w.is_tucked(&a) && w.is_tucked(&b));
    t.check("y se recuerda", load(&state_path()).first().is_some_and(|s| s.folded));
    a.set_mark(Some(antterm_core::notify::Mark::Failed));
    b.set_mark(Some(antterm_core::notify::Mark::Done));
    t.check("enseña la peor marca", w.groups()[0].mark == Some(antterm_core::notify::Mark::Failed));
    t.shot("grupos-plegado").await;
    a.set_mark(None);
    b.set_mark(None);
    t.app.perform("goto_tab:4");
    t.until("los atajos llegan a las escondidas, y la elegida se ve", || Rc::ptr_eq(&t.tab(), &a) && !w.is_tucked(&a) && w.groups()[0].folded).await;
    t.until("con el foco", || t.focused()).await;
    t.app.perform("toggle_tab_group");
    t.check("la acción despliega", !w.groups()[0].folded);
    w.toggle_fold("api");
    w.bar.clicked_group("api", 1);
    w.bar.clicked_group("api", 2);
    t.check("doble clic renombra sin cambiar el plegado", w.bar.renaming_group().as_deref() == Some("api") && w.groups()[0].folded);
    w.bar.entry().unwrap().set_text("  ");
    w.bar.end_rename(true);
    t.check("vacío deja el que tenía", keys(&w) == ["api"]);
    w.toggle_fold("api");

    // Ratón, con las medidas de la lista
    let list_of = w.bar.root.child().and_downcast::<gtk::Viewport>().and_then(|v| v.child()).unwrap();
    let mid = |t: &Rc<Tab>| w.bar.spot(t, &list_of).map_or(0.0, |(r, _)| (r.y() + r.height() / 2.0) as f64);
    settle().await;
    w.bar.drag(&c, 20.0, mid(&a) + 5.0);
    w.bar.drag_ended();
    t.check("arrastrar a un grupo la mete", c.group.borrow().as_deref() == Some("api") && names(&w) == list(&["x", "b", "a", "c"]));
    settle().await;
    w.bar.drag(&c, 20.0, mid(&x) + 16.0);
    w.bar.drag_ended();
    t.check("y fuera la saca", c.group.borrow().is_none() && names(&w) == list(&["x", "c", "b", "a"]));
    settle().await;
    w.bar.drag(&a, 20.0, 5000.0);
    w.bar.drag_ended();
    t.check("también por debajo de todo", a.group.borrow().is_none());
    w.set_group(&a, Some("api"));
    w.set_group(&c, Some("web"));
    settle().await;
    // Soltar en el centro de otra: grupo nuevo con las dos, y nada cambia hasta soltar
    w.set_group(&c, None);
    settle().await;
    let still = names(&w);
    w.bar.drag(&c, 20.0, mid(&x) - 18.0);
    t.check("entre dos, una línea", w.bar.shows("drop-before") && !w.bar.shows("drop-onto"));
    t.shot("arrastre-ordenar").await;
    w.bar.drag(&c, 20.0, mid(&x));
    t.check("sobre otra se resalta y nada se mueve", w.bar.shows("drop-onto") && !w.bar.shows("drop-before") && names(&w) == still && c.group.borrow().is_none());
    t.shot("arrastre-agrupar").await;
    w.bar.drag_ended();
    t.check("al soltar, grupo con las dos y el nombre listo", w.bar.renaming_group().as_deref() == Some("Grupo") && w.groups().last().is_some_and(|g| g.count == 2) && !w.bar.shows("drop-onto") && !w.bar.shows("dragged"));
    w.bar.entry().unwrap().set_text("juntas");
    w.bar.end_rename(true);
    t.check("que se escribe sin más", keys(&w).last().map(String::as_str) == Some("juntas"));
    t.to(&x).await;
    w.toggle_fold("api");
    settle().await;
    let into = w.bar.group_spot("api", &list_of).unwrap();
    w.bar.drag(&x, 20.0, (into.y() + into.height() / 2.0) as f64);
    w.bar.drag_ended();
    t.check("sobre la cabecera, entra", x.group.borrow().as_deref() == Some("api") && w.groups()[0].folded);
    w.toggle_fold("api");
    w.set_group(&x, None);
    w.set_group(&c, Some("web"));
    settle().await;
    let api = w.bar.group_spot("api", &list_of).unwrap();
    w.bar.drag_group("web", 20.0, (api.y() + 4.0) as f64);
    w.bar.drag_ended();
    t.check("arrastrar la cabecera mueve el grupo", keys(&w) == ["web", "api"]);
    w.set_color(&a, TabColor::parse("green"));
    t.shot("grupos-a-mano").await;
    for p in ["top", "right", "left"] {
        t.app.perform(&format!("tab_position:{p}"));
        settle().await;
        t.check(&format!("{p}: cabeceras a la vista"), w.bar.group_spot("web", &w.win).is_some_and(|r| r.width() > 20.0 && r.height() > 20.0));
        t.shot(&format!("grupos-{p}")).await
    }

    // Nombres repetidos o raros
    w.rename_group("web", "api");
    t.check("con el nombre de otro se unen", keys(&w) == ["api"] && w.groups()[0].count == 3);
    w.rename_group("api", &format!("../\u{202e}<b>_&\"{}", "ñ".repeat(300)));
    let odd = keys(&w)[0].clone();
    t.check("un nombre raro no rompe nada", w.groups().len() == 1 && load(&state_path()).first().is_some_and(|s| s.group.as_ref() == Some(&odd)));
    settle().await;
    t.check("ni ensancha la barra", w.bar.root.width() < 260);
    w.rename_group(&odd, "api");
    w.set_group(&c, None);
    t.to(&a).await;
    w.toggle_fold("api");
    let (d, _) = (t.open("d").await, w.remove(&a));
    w.remove(&d);
    t.check("cerrar la elegida de un grupo plegado", w.tabs.borrow().len() == 3);
    w.set_group(&c, Some("solo"));
    w.toggle_fold("solo");
    w.remove(&c);
    t.check("el grupo se va con su última pestaña", keys(&w) == ["api"]);

    // Un clic no mueve nada bajo el puntero hasta soltar
    let p = t.open("p").await;
    w.set_group(&p, Some("P"));
    let q = t.open("q").await;
    w.set_group(&q, Some("Q"));
    if !w.groups()[0].folded {
        w.toggle_fold("api")
    }
    t.to(&b).await;
    settle().await;
    let top = |k: &str| w.bar.group_spot(k, &list_of).map_or(0.0, |r| r.y());
    let (y, before_q) = (mid(&p) - 15.0, top("Q"));
    w.bar.press(1, 1, 60.0, y);
    settle().await;
    t.check("al pulsar elige, y la barra no se mueve", Rc::ptr_eq(&t.tab(), &p) && top("Q") == before_q);
    w.bar.release(1);
    w.bar.drag_ended();
    settle().await;
    t.check("ni pliega el grupo que quede debajo", w.groups().iter().skip(1).all(|g| !g.folded));
    t.check("al soltar se esconde la otra", w.is_tucked(&b) && top("Q") < before_q);
    w.toggle_fold("Q");
    t.to(&q).await;
    w.drop_tab(&q, 0, None);
    w.set_group(&q, Some("Q"));
    t.check("un grupo nuevo no nace plegado", !w.groups().iter().any(|g| g.key == "Q" && g.folded));
    t.to(&x).await;
    w.restore(&antterm_core::SavedTab { name: Some("r".into()), color: None, directory: None, history: None, group: Some("Q".into()), folded: false });
    t.check("volver a abrir una no adelanta su grupo", keys(&w) == ["api", "P", "Q"] && w.groups()[2].count == 2);
    for n in ["p", "q", "r"] {
        let gone = w.tabs.borrow().iter().find(|t| t.name.borrow().as_deref() == Some(n)).cloned();
        gone.iter().for_each(|t| w.remove(t))
    }

    // Por repositorio
    let a = open_at("a", "gr/api").await;
    let c = open_at("c", "gr/api").await;
    w.set_group(&a, Some("api"));
    w.set_group(&c, None);
    t.app.perform("tab_groups:repository");
    let label_order = |w: &Window| w.groups().into_iter().map(|g| g.name).collect::<Vec<_>>();
    let label = |w: &Window| { let mut v: Vec<_> = w.groups().into_iter().map(|g| g.name).collect(); v.sort(); v };
    t.until("agrupa por repositorio", || label(&w) == ["api", "web"] && x.key.borrow().is_none()).await;
    t.check("queda en la configuración", config().contains("\ntab-groups = repository\n"));
    t.check("los puestos a mano se conservan", a.group.borrow().as_deref() == Some("api"));
    let (shop, order) = (a.key.borrow().clone().unwrap(), names(&w));
    t.app.perform("new_tab_group");
    t.app.perform("ungroup_tab");
    w.bar.begin_rename_group(&shop);
    t.check("no se renombran ni se deshacen", w.bar.entry().is_none() && names(&w) == order);
    settle().await;
    w.bar.drag(&a, 20.0, mid(&x));
    w.bar.drag_ended();
    t.check("ni se sacan arrastrando", a.key.borrow().as_ref() == Some(&shop));
    t.shot("grupos-repositorio").await;
    t.to(&c).await;
    c.active().send_text("sleep 0.5; cd ~/gr/web\r");
    w.bar.begin_rename(&x);
    w.bar.entry().unwrap().set_text("equis");
    t.until("cd mientras se escribe", || c.place.borrow().as_ref().is_some_and(|p| p.root.ends_with("/gr/web"))).await;
    t.check("no mueve nada ni quita el campo", c.key.borrow().as_ref() == Some(&shop) && w.bar.entry().is_some_and(|e| e.text() == "equis"));
    w.bar.end_rename(true);
    t.check("al acabar, sí", c.key.borrow().as_ref() != Some(&shop) && x.name.borrow().as_deref() == Some("equis"));
    w.rename(&x, "x");
    let web = c.key.borrow().clone().unwrap();
    w.move_group(&web, usize::MAX);
    let first = label_order(&w);
    t.to(&x).await;
    t.view().send_text("cd ~/gr/web\r");
    t.until("x entra en su repositorio", || x.key.borrow().as_ref().is_some_and(|k| k.ends_with("/gr/web"))).await;
    t.check("cd no cambia el orden de los grupos", label_order(&w) == first && names(&w).last() == Some(&Some("x".into())));
    t.view().send_text("cd /usr/share\r");
    t.until("y vuelve a quedar suelta", || x.key.borrow().is_none()).await;
    w.move_group(&shop, 0);
    t.app.perform("tab_groups:manual");
    t.check("al volver, los de antes", keys(&w) == ["api"]);

    // Vuelven en su grupo y plegado
    w.set_pinned(&a, true);
    t.to(&x).await;
    if !w.groups()[0].folded {
        w.toggle_fold("api")
    }
    let hold = t.app.gtk.hold();
    w.force_close();
    t.until("sin ventanas", || t.app.windows.borrow().is_empty()).await;
    t.app.perform("new_window");
    let w = t.win();
    t.check("vuelven en su grupo y plegado, con una suelta", keys(&w) == ["api"] && w.groups()[0].folded && w.groups()[0].count == 2 && t.tab().group.borrow().is_none());
    drop(hold);
    t.until("la ventana se dibuja", || t.view().is_mapped() && t.view().width() > 200).await;
    ui::ASKED.with_borrow_mut(|a| a.clear());
    w.close_group("api");
    t.check("cerrar el grupo pregunta y lo cierra entero", ui::ASKED.with_borrow(|a| a == "¿Cerrar las 2 pestañas de «api»?") && w.groups().is_empty() && saved().is_empty());

    // Fuentes
    let ctx = || w.win.create_pango_context();
    let family = ctx().list_families().iter().map(|f| f.name().to_string()).next().unwrap();
    t.check("un peso en el nombre se encuentra", crate::draw::resolve(&ctx(), &format!("{family} Light")) == Some((family.clone(), Some(300))));
    t.check("un nombre instalado manda", crate::draw::resolve(&ctx(), &family) == Some((family, None)));
    t.app.reload(Config { font_family: "No Existe Light".into(), ..before.clone() });
    t.check("una que no está se avisa", t.app.problems().iter().any(|p| p.contains("No Existe Light")));
    t.app.reload(before.clone());
    t.check("la rama la dibuja la app", crate::boxes::handles(0xE0A0));
    t.app.perform("clear_screen");
    t.view().send_text("clear; printf '\\356\\202\\240 main \\356\\202\\260 \\357\\204\\246 \\357\\200\\223\\n'\r");
    t.shot("iconos").await;
    t.app.perform("tab_position:top");
    t.app.reload(before);
    w.rename(&t.tab(), "");
    t.until("como antes de los grupos", || !w.bar.root.is_visible() && t.focused()).await
}
