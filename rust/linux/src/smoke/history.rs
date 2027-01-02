//! Histórico: guardar, reabrir y su ventana.
use super::*;
use crate::history::History;
use crate::recorder::layout;
use crate::window::{Launch, Window};
use antterm_core::history::{history_dir, unix_now, wait_before_save, Entry, Panes, SavedPane, Store};
use antterm_core::split::Axis;
use antterm_core::tabs::{load, state_path};
use antterm_core::{SavedTab, TabColor};

/// Todo lo que hay escrito en el histórico.
fn on_disk() -> String {
    fn walk(d: &std::path::Path, out: &mut String) {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if f.path().is_dir() { walk(&f.path(), out) } else { *out += &std::fs::read_to_string(f.path()).unwrap_or_default() }
        }
    }
    let mut s = String::new();
    walk(&history_dir(), &mut s);
    s
}
fn text(v: &TerminalView) -> String {
    v.session().with(|t| t.screen_text())
}
async fn pause(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await
}
impl Test {
    fn store(&self) -> std::sync::Arc<Store> {
        self.app.recorder.store().expect("sin almacén")
    }
    fn window(&self) -> Rc<Window> {
        self.app.current().expect("sin ventana")
    }
    async fn fresh(&self, name: &str) -> Rc<Tab> {
        let old = self.view();
        self.app.perform("new_tab");
        self.shell_after(&old).await;
        self.window().rename(&self.tab(), name);
        self.tab()
    }
    /// Espera a que el panel activo sea otro y su shell escriba.
    async fn shell_after(&self, old: &TerminalView) {
        self.until("shell listo", || self.view() != *old && self.view().session().with(|t| t.cursor_x() > 0)).await
    }
    async fn say(&self, command: &str, expect: &str) {
        self.view().send_text(&format!("{command}\r"));
        self.until(&format!("sale «{expect}»"), || text(&self.view()).lines().any(|l| l.trim_end() == expect)).await
    }
    fn close(&self) {
        self.window().remove(&self.tab())
    }
    async fn undo(&self) {
        let old = self.view();
        self.app.perform("reopen_tab");
        self.shell_after(&old).await
    }
    fn names(&self) -> Vec<String> {
        self.window().tabs.borrow().iter().map(|t| t.name.borrow().clone().unwrap_or_default()).collect()
    }
}

pub async fn history(t: &Test) {
    while t.window().tabs.borrow().len() > 1 {
        t.close()
    }
    t.app.perform("reset");
    let base = (*t.app.config()).clone();
    t.check("sin empezar no hay nada en disco", !history_dir().exists());
    t.app.start_history();
    let (store, r) = (t.store(), t.app.recorder.clone());
    let closed = || store.closed();

    // Cerrar y reabrir
    t.fresh("vacía").await;
    t.close();
    t.check("una pestaña sin usar no se guarda", closed().is_empty() && !on_disk().contains("title"));
    let a = t.fresh("api").await;
    t.window().set_color(&a, Some(TabColor::Red));
    t.say("cd /usr/share; printf '\\033[31mcolo''rada\\033[0m\\n'", "colorada").await;
    pause(500).await;
    t.close();
    t.check("al cerrarla entra en el histórico", closed().len() == 1 && closed()[0].name.as_deref() == Some("api") && closed()[0].panes[0].directory.as_deref() == Some("/usr/share"));
    t.undo().await;
    let v = t.view();
    let s = text(&v);
    t.check("vuelve con contenido y nota", s.contains("\ncolorada\n") && s.contains("── Sesión anterior · ") && t.tab().color.get() == Some(TabColor::Red) && *t.tab().name.borrow() == Some("api".into()));
    t.check("con su color de texto", v.session().with(|t| (0..t.rows()).any(|y| t.line(t.view_top() + y).is_some_and(|l| l.text().trim_end() == "colorada" && l.cells[0].fg == 0x0100_0001))));
    t.check("en su carpeta, y sale del histórico", v.session().working_directory().as_deref() == Some("/usr/share") && closed().is_empty());
    t.shot("h1-reabierta").await;
    t.say("echo sigo $((6*7))", "sigo 42").await;
    for _ in 0..3 {
        t.close();
        t.undo().await
    }
    t.check("sin usarla no se duplica ni acumula notas", closed().is_empty() && text(&t.view()).matches("Sesión anterior").count() == 2 && text(&t.view()).contains("sigo 42"));
    t.close();
    r.clear();
    t.check("vaciar", closed().is_empty() && !on_disk().contains("colorada"));

    // Dividir nada más abrir la pestaña, antes de que la ventana devuelva el foco pendiente
    t.app.perform("new_tab");
    let old = t.view();
    t.app.perform("new_split:right");
    let new = t.view();
    pause(500).await;
    t.check("al dividir enseguida, el foco se queda en el panel nuevo", new != old && t.view() == new && new.is_focus());
    t.close();
    r.clear();

    // Divisiones
    let d = t.fresh("div").await;
    t.say("echo U''NO", "UNO").await;
    for (way, name) in [("new_split:right", "DOS"), ("new_split:down", "TRES")] {
        let old = t.view();
        t.app.perform(way);
        t.shell_after(&old).await;
        t.say(&format!("echo {}''{}", &name[..1], &name[1..]), name).await
    }
    let shape = layout(&d.splits.tree().unwrap(), &d.panes());
    // Un espacio abre una copia limpia y conserva la ventana en curso.
    {
        use antterm_core::history::workspace;
        let original = t.window();
        let path = home().join("test.antterm");
        workspace::save(&path, &[original.snapshot()]).unwrap();
        let saved = workspace::load(&path).unwrap().pop().unwrap();
        let active = saved.tabs[saved.selected].active;
        let copy = Window::create(&t.app, Launch::default(), Some(saved)).unwrap();
        let tab = copy.current().unwrap();
        t.until("el espacio abre un shell nuevo", || tab.active().session().with(|s| s.cursor_x() > 0)).await;
        t.check("espacio con divisiones y foco", tab.panes()[active] == tab.active()
            && layout(&tab.splits.tree().unwrap(), &tab.panes()) == shape && tab.name.borrow().as_deref() == Some("div"));
        t.check("sin texto anterior ni entrada compartida", !text(&tab.active()).contains("TRES") && tab.record.borrow().id.is_none());
        copy.force_close();
        original.win.present();
        t.until("la ventana original sigue abierta", || Rc::ptr_eq(&t.tab(), &d)).await;
    }
    t.close();
    t.undo().await;
    let d = t.tab();
    t.check("vuelven las divisiones", layout(&d.splits.tree().unwrap(), &d.panes()) == shape && d.panes().len() == 3);
    t.check("cada panel con lo suyo", d.panes().iter().zip(["UNO", "DOS", "TRES"]).all(|(v, n)| text(v).contains(&format!("\n{n}\n"))));
    pause(300).await;
    t.app.perform("close_surface");
    t.until("un panel cerrado queda como pestaña propia", || d.panes().len() == 2 && closed().len() == 1 && store.text(&closed()[0].id, 0).is_some_and(|s| s.contains("\nUNO"))).await;
    t.close();
    r.clear();

    // Una ventana entera
    let main = t.window();
    let old = t.view();
    let w = Window::new(&t.app, Launch::default()).unwrap();
    t.until("otra ventana", || t.app.windows.borrow().len() == 2).await;
    w.tabs.borrow()[0].active().session().write(b"\r".to_vec());
    for n in ["w2", "w3"] {
        w.add_tab(Launch::default(), None).unwrap();
        let x = w.current().unwrap();
        w.rename(&x, n);
        x.active().session().write(b"\r".to_vec())
    }
    let first = w.tabs.borrow()[0].clone();
    w.rename(&first, "w1");
    pause(500).await;
    w.force_close();
    t.until("cerrar la ventana guarda sus tres", || t.app.windows.borrow().len() == 1 && store.last_group().iter().filter_map(|e| e.name.clone()).collect::<Vec<_>>() == ["w1", "w2", "w3"]).await;
    main.win.present();
    t.undo().await;
    t.check("y vuelven juntas, en orden", t.names().ends_with(&["w1".into(), "w2".into(), "w3".into()]) && closed().is_empty() && t.view() != old);

    // Guardado automático y borrar la pantalla
    let settle = || t.tab().record.borrow_mut().stop();
    settle();
    r.wait.set(|_| Duration::from_millis(300));
    t.say("echo se-guarda''-solo", "se-guarda-solo").await;
    t.until("se guarda sin cerrar nada", || on_disk().contains("\nse-guarda-solo")).await;
    r.wait.set(|_| Duration::from_secs(60));
    settle();
    t.app.perform("clear_screen");
    r.clear(); // espera a la cola
    t.check("borrar la pantalla lo borra del disco", !on_disk().contains("se-guarda-solo") && t.tab().record.borrow().id.is_some());
    r.wait.set(|n| if n == 0 { Duration::from_millis(500) } else { wait_before_save(n) });
    settle();
    t.tab().record.borrow_mut().saved_at = None;
    t.view().send_text("yes contenido\r");
    let (mut seen, mut saves, end) = (None, 0, Instant::now() + Duration::from_secs(3));
    let (mut worst, mut last) = (Duration::ZERO, Instant::now());
    while Instant::now() < end {
        pause(5).await;
        worst = worst.max(last.elapsed());
        last = Instant::now();
        let at = t.tab().record.borrow().saved_at;
        if at != seen {
            (seen, saves) = (at, saves + 1)
        }
    }
    println!("  con `yes`, la mayor pausa: {} ms", worst.as_millis());
    t.check("con `yes` se guarda una sola vez en 3 s", saves == 1);
    t.view().send_text("\x03");
    r.wait.set(wait_before_save);
    while t.window().tabs.borrow().len() > 1 {
        t.close()
    }
    r.clear();

    // Un guardado que falla: el temporal no se puede crear una vez.
    let block = |id: &str| std::os::unix::fs::symlink("/no/existe/x", history_dir().join(id).join(format!(".0.ansi.{}", std::process::id()))).unwrap();
    let b = t.fresh("falla").await;
    t.say("echo antes''-visto", "antes-visto").await;
    r.wait.set(|_| Duration::from_millis(300));
    b.record.borrow_mut().stop();
    r.changed(&b);
    t.until("guardada", || on_disk().contains("\nantes-visto")).await;
    pause(500).await;
    let id = b.record.borrow().id.clone().unwrap();
    block(&id);
    t.say("echo despues''-visto", "despues-visto").await;
    t.until("un guardado que falla se repite solo", || on_disk().contains("\ndespues-visto")).await;
    pause(500).await;
    block(&id);
    t.app.perform("clear_screen");
    r.clear();
    t.check("y si falla al borrar la pantalla, lo borrado no se queda", !on_disk().contains("despues-visto"));
    t.until("ni se pierde la pestaña", || store.get(&id).is_some()).await;
    r.wait.set(wait_before_save);
    t.close();
    r.clear();

    // Fijadas, con otra copia de la app que tiene una abierta
    let other = Store::open(&history_dir()).unwrap();
    let pin = |name: &str, closed: Option<i64>| Entry {
        id: other.new_id(), title: "sh".into(), name: Some(name.into()), color: None, pinned: true, tab_group: None, layout: Panes::One(0), panes: vec![SavedPane { directory: Some("/usr/share".into()), command: None }],
        updated: unix_now(), closed, group: "7".into(), order: 0, by_app: true,
    };
    let (alive, saved) = (pin("viva", None), pin("guardada", Some(unix_now())));
    for e in [&alive, &saved] {
        other.save(e, &[Some("texto\r\n".into())]).unwrap()
    }
    let kept = t.app.windows.take();
    t.app.parked.replace([&alive, &saved].map(|e| SavedTab { name: e.name.clone(), color: None, directory: Some("/usr/share".into()), history: Some(e.id.clone()), group: None, folded: false }).to_vec());
    t.app.tabs_changed();
    let w = Window::new(&t.app, Launch::default()).unwrap();
    t.check("al arrancar no se olvida ninguna fijada", load(&state_path()).len() == 2);
    let has = |n: usize| w.tabs.borrow()[n].record.borrow().id.clone();
    t.check("la que tiene abierta otra copia no se toca", has(0) != Some(alive.id.clone()) && has(1) == Some(saved.id.clone()));
    r.delete(&alive.id);
    t.check("ni se borra", other.text(&alive.id, 0).is_some());
    let mut all = kept;
    all.extend(t.app.windows.take());
    t.app.windows.replace(all);
    w.force_close();
    t.until("cerrada", || t.app.windows.borrow().len() == 1).await;
    t.app.parked.take();
    t.app.tabs_changed();
    drop(other);
    t.window().win.present();
    r.clear();
    let f = t.fresh("fija").await;
    t.window().set_pinned(&f, true);
    t.say("echo de-la''-fija", "de-la-fija").await;
    let w = Window::new(&t.app, Launch::default()).unwrap();
    let x = w.tabs.borrow()[0].clone();
    w.rename(&x, "aparte");
    w.set_pinned(&x, true);
    x.active().session().write(b"echo hola\r".to_vec());
    pause(600).await;
    w.force_close();
    let id = store.last_group().first().map(|e| e.id.clone());
    t.check("la fijada recuerda su entrada", id.is_some() && load(&state_path()).iter().any(|s| s.name.as_deref() == Some("aparte") && s.history == id));
    main.win.present();
    t.undo().await;
    t.check("y reabrirla no la duplica", load(&state_path()).iter().filter(|s| s.name.as_deref() == Some("aparte")).count() == 1 && t.app.parked.borrow().is_empty() && t.tab().pinned.get());
    while t.window().tabs.borrow().len() > 1 {
        let x = t.window().tabs.borrow()[0].clone();
        t.window().remove(&x)
    }
    r.clear();

    // Aviso de la última vez
    let previous = Store::open(&history_dir()).unwrap();
    let make = |name: Option<&str>, dir: &str, command: Option<&str>, ago: i64, by_app: bool| Entry {
        id: previous.new_id(), title: "sh".into(), name: name.map(Into::into), color: None, pinned: false, tab_group: None, layout: Panes::One(0),
        panes: vec![SavedPane { directory: Some(dir.into()), command: command.map(Into::into) }], updated: unix_now() - ago, closed: Some(unix_now() - ago),
        group: if by_app { "9".into() } else { previous.new_id() }, order: 0, by_app,
    };
    for (i, n) in ["ayer 1", "ayer 2"].into_iter().enumerate() {
        previous.save(&Entry { order: i, ..make(Some(n), "/usr/share", Some("ls"), 0, true) }, &[Some(format!("de {n}\r\n"))]).unwrap()
    }
    t.app.start_history();
    t.app.offer_session();
    let shown = || t.window().notice.borrow().is_some();
    t.check("el aviso aparece", shown());
    t.shot("h2-aviso").await;
    t.app.hide_notice();
    t.app.offer_session();
    t.say("echo hola", "hola").await;
    t.until("se va al ejecutar algo", || !shown()).await;
    t.app.offer_session();
    let old = t.view();
    let b = t.window().notice.borrow().as_ref().and_then(|b| b.first_child()).and_downcast::<gtk::Button>().unwrap();
    b.emit_clicked();
    t.shell_after(&old).await;
    t.check("el botón las abre", t.names().ends_with(&["ayer 1".into(), "ayer 2".into()]) && !shown() && text(&t.view()).contains("de ayer 2"));

    window(t, &make, &previous).await;

    // Sin histórico
    let kept = t.tab().record.borrow().id.clone().unwrap();
    t.app.reload(Config { tab_history: false, ..base.clone() });
    t.check("al desactivarlo se borra lo de las abiertas", store.get(&kept).is_none() && t.tab().record.borrow().id.is_none());
    t.say("echo sin''-rastro", "sin-rastro").await;
    t.close();
    t.check("y no se guarda nada", !on_disk().contains("sin-rastro") && closed().is_empty());
    t.app.reload(base)
}

async fn window(t: &Test, make: &dyn Fn(Option<&str>, &str, Option<&str>, i64, bool) -> Entry, previous: &Store) {
    t.app.recorder.clear();
    let two = Entry {
        layout: Panes::Split { axis: Axis::Horizontal, ratio: 0.5, a: Panes::One(0).into(), b: Panes::One(1).into() }, color: Some(TabColor::Red),
        panes: vec![SavedPane { directory: Some("/usr/share".into()), command: Some("npm test".into()) }, SavedPane { directory: Some("/usr/bin".into()), command: None }],
        ..make(Some("servidor"), "", None, 0, false)
    };
    previous.save(&two, &[Some("$ npm test\r\n\x1b[32m✓ 42 pruebas\x1b[0m\r\n\x1b[1;31mun aviso\x1b[0m\r\n".into()), Some("segundo panel\r\n".into())]).unwrap();
    previous.save(&make(None, "/usr/share", Some("git push"), 86_400, false), &[Some("Todo AL DÍA en origin\r\n".into())]).unwrap();
    previous.save(&make(Some("viejo"), "/usr/bin", None, 5 * 86_400, false), &[Some("nada\r\n".into())]).unwrap();
    let open = |t: &Test| {
        t.app.perform("show_history");
        t.app.history.borrow().clone().unwrap()
    };
    let h: Rc<History> = open(t);
    let rows = |h: &History| h.rows.borrow().iter().map(|r| r.entry.name.clone().unwrap_or_default()).collect::<Vec<_>>();
    let preview = |h: &History| { let b = h.preview.buffer(); b.text(&b.start_iter(), &b.end_iter(), false).to_string() };
    t.until("lista por días", || rows(&h) == ["servidor", "", "viejo"] && h.rows.borrow()[0].day == "Hoy" && h.rows.borrow()[1].day == "Ayer").await;
    t.until("vista previa de todos sus paneles", || { let p = preview(&h); p.contains("✓ 42 pruebas") && p.contains("/usr/bin\nsegundo panel") }).await;
    pause(400).await;
    let picture = |name: &str| {
        let (p, s) = (gtk::WidgetPaintable::new(Some(&h.win)), gtk::Snapshot::new());
        p.snapshot(&s, h.win.width() as f64, h.win.height() as f64);
        let texture = s.to_node().and_then(|n| Some(h.win.native()?.renderer()?.render_texture(n, None)));
        t.check(&format!("captura {name}"), texture.is_some_and(|x| x.save_to_png(format!("{}/{name}.png", t.dir)).is_ok()))
    };
    picture("h3-historico");
    for (q, expect) in [("SERVI", vec!["servidor"]), ("usr/bin", vec!["servidor", "viejo"]), ("al día", vec![""]), ("nada de esto", vec![])] {
        h.entry.set_text(q);
        t.until(&format!("busca «{q}»"), || !h.busy.get() && rows(&h) == expect).await;
        if q == "al día" {
            t.check("con la línea encontrada", h.rows.borrow()[0].found.as_deref() == Some("Todo AL DÍA en origin"));
            glib::timeout_future(Duration::from_millis(150)).await; // que se pinte
            picture("h4-buscar")
        }
    }
    h.entry.set_text("");
    t.until("sin búsqueda, todas", || rows(&h).len() == 3).await;
    h.select(2);
    let old = h.selected().unwrap();
    h.delete();
    t.until("borrar una", || rows(&h).len() == 2).await;
    t.check("quita también su carpeta", !history_dir().join(old).exists());
    // Reabrir desde fuera también cambia la lista, y con dos ventanas vuelve a la que lo pidió.
    let main = t.window();
    previous.save(&make(Some("reciente"), "/usr/bin", None, -5, false), &[Some("r\r\n".into())]).unwrap();
    h.reload();
    t.until("la nueva", || rows(&h).len() == 3).await;
    let before = t.view();
    main.win.present();
    t.app.perform("reopen_tab");
    t.shell_after(&before).await;
    t.until("lo reabierto por atajo sale de la lista", || rows(&h).len() == 2).await;
    t.close();
    h.reload();
    t.until("cerrada otra vez", || rows(&h).len() == 3).await;
    h.select(0);
    h.delete();
    t.until("quedan dos", || rows(&h).len() == 2).await;
    let second = Window::new(&t.app, Launch::default()).unwrap();
    pause(400).await;
    let before = main.current().unwrap().active();
    h.select(1);
    h.entry.set_text("SERVI");
    h.enter();
    t.until("Intro nada más escribir reabre lo buscado, donde se pidió", || main.current().is_some_and(|x| x.name.borrow().as_deref() == Some("servidor"))).await;
    second.force_close();
    t.until("una ventana", || t.app.windows.borrow().len() == 1).await;
    main.win.present();
    t.shell_after(&before).await;
    t.check("reabre con sus paneles y se quita de en medio", t.tab().panes().len() == 2 && t.names().last().map(String::as_str) == Some("servidor") && !h.win.is_visible());
    t.until("con el foco en el terminal", || t.view().is_focus()).await;
    let h = open(t);
    t.until("ya no está en la lista", || rows(&h) == [""]).await;
    h.ask_clear();
    t.check("vaciar pregunta", ui::ASKED.with_borrow(|a| a.contains("Vaciar el histórico")));
    t.until("y deja la lista vacía", || rows(&h).is_empty() && !h.busy.get()).await;
    let id = t.tab().record.borrow().id.clone().unwrap();
    t.check("sin tocar las abiertas", t.store().get(&id).is_some());
    h.win.close();
    t.close();
    t.app.recorder.clear()
}
