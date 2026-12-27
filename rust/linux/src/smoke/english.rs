//! Recorrido con la app en inglés: abre cada ventana, menú y pregunta, y falla si queda algo en español.
use super::*;
use crate::window::Window;
use antterm_core::catalog::foreign;
use antterm_core::lang::Lang;
use gtk::gio;

const COMMON: &str = "cursor-style-blink = false\nconfirm-close-surface = true\ncommand-cards = true\n";
/// El ancho mínimo que se le puede pedir al panel Git y el que necesita con todos sus botones a la vista; en español son 310 y en inglés, 319 (323 con el GTK de Nix).
const PANEL: i32 = 280;
const PANEL_NEEDS: i32 = 330;
/// El ancho mínimo de la barra de pestañas.
const BAR: i32 = 120;

/// Una palabra española, un signo que solo usa el español, una variable sin sustituir o una clave sin texto.
fn is_wrong(s: &str) -> bool {
    let key = || {
        let zones = ["app", "cards", "cli", "common", "config", "git", "history", "keys", "menu", "notify", "pr", "tabs", "tasks", "terminal"];
        s.split_once('.').is_some_and(|(zone, rest)| zones.contains(&zone) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_lowercase() || "._".contains(c)))
    };
    foreign(s, Lang::En).is_some() || s.contains(|c| "áéíóúñ¿¡«»{}".contains(c)) || key()
}
fn titles(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        out.extend(m.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>()));
        ["section", "submenu"].iter().filter_map(|l| m.item_link(i, l)).for_each(|m| titles(&m, out))
    }
}
/// Lo que enseña un elemento y lo que cuelga de él: textos, ayudas, textos de fondo y menús. Las etiquetas de
/// accesibilidad no se pueden leer desde aquí: de esas solo responde la prueba del código, `rust_has_no_loose_texts`.
fn texts(w: &gtk::Widget, out: &mut Vec<String>) {
    if !w.get_visible() {
        return;
    }
    for name in ["label", "text", "title", "placeholder-text", "tooltip-text"] {
        if w.find_property(name).is_some_and(|p| p.value_type() == String::static_type()) {
            out.extend(w.property::<Option<String>>(name))
        }
    }
    let menu = w.downcast_ref::<gtk::MenuButton>().and_then(|b| b.menu_model()).or(w.downcast_ref::<gtk::PopoverMenu>().and_then(|p| p.menu_model()));
    if let Some(m) = menu {
        titles(&m, out)
    }
    let mut next = w.first_child();
    while let Some(w) = next {
        texts(&w, out);
        next = w.next_sibling()
    }
}
fn windows() -> Vec<gtk::Window> {
    gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast().ok()).filter(|w: &gtk::Window| w.is_visible()).collect()
}
impl Test {
    /// Comprueba un elemento: está en inglés y contiene estos textos.
    fn english(&self, what: &str, w: &impl IsA<gtk::Widget>, expected: &[&str]) {
        let mut all = Vec::new();
        texts(w.as_ref(), &mut all);
        self.clean(what, all, expected)
    }
    fn clean(&self, what: &str, mut all: Vec<String>, expected: &[&str]) {
        all.retain(|s| !s.trim().is_empty());
        let wrong: Vec<_> = all.iter().filter(|s| is_wrong(s)).collect();
        let missing: Vec<_> = expected.iter().filter(|e| !all.iter().any(|s| s.contains(**e))).collect();
        self.check(&format!("{what}: {} textos en inglés", all.len()), !all.is_empty() && wrong.is_empty() && missing.is_empty());
        if !wrong.is_empty() || !missing.is_empty() {
            println!("  mal: {wrong:?}\n  faltan: {missing:?} en {all:?}")
        }
    }
    async fn picture(&self, w: &impl IsA<gtk::Window>, name: &str) {
        pause(Duration::from_millis(300)).await;
        let w = w.as_ref();
        let render = || {
            let (p, s) = (gtk::WidgetPaintable::new(Some(w)), gtk::Snapshot::new());
            p.snapshot(&s, w.width() as f64, w.height() as f64);
            s.to_node().and_then(|n| Some(w.native()?.renderer()?.render_texture(n, None)))
        };
        // Con el equipo cargado, una ventana recién abierta puede tardar en dibujarse.
        let mut texture = render();
        for _ in 0..50 {
            if texture.is_some() {
                break;
            }
            pause(Duration::from_millis(100)).await;
            texture = render()
        }
        self.check(&format!("captura {name}"), texture.is_some_and(|x| x.save_to_png(format!("{}/{name}.png", self.dir)).is_ok()))
    }
    /// La pregunta o el aviso que abre `f`, de verdad; se cierra sin aceptar.
    async fn dialog(&self, what: &str, expected: &[&str], f: impl FnOnce()) {
        let old = windows();
        let new = || windows().into_iter().find(|w| !old.contains(w));
        f();
        self.until(&format!("se abre: {what}"), || new().is_some()).await;
        if let Some(w) = new() {
            self.english(what, &w, expected);
            self.picture(&w, &format!("pregunta-{}", what.replace(' ', "-"))).await;
            w.close();
            self.until("y se cierra", || new().is_none()).await
        }
    }
    /// Abre una ventana con esta configuración y espera a su shell.
    async fn fresh_window(&self, extra: &str) -> Rc<Window> {
        self.app.reload(Config::parse(&format!("{COMMON}{extra}")));
        let (old, before) = (self.view(), self.app.current().unwrap());
        // La nueva empieza en la carpeta de esta: que no sea un repositorio.
        old.send_text("cd /\r");
        self.until("fuera", || old.session().working_directory().as_deref() == Some("/")).await;
        self.app.perform("new_window");
        self.until("ventana nueva", || self.app.windows.borrow().iter().any(|w| !Rc::ptr_eq(w, &before))).await;
        // El escritorio virtual reparte el ancho entre las ventanas abiertas, y puede no dar el foco a la nueva hasta que se cierra esta.
        before.force_close();
        self.until("con su shell", || self.view() != old && self.view().session().with(|t| t.cursor_x() > 0)).await;
        self.until("a todo lo ancho", || self.app.current().is_some_and(|w| w.win.width() > 1000)).await;
        self.app.current().unwrap()
    }
}

pub async fn english(t: &Test) {
    // Aquí las preguntas se abren de verdad.
    ui::AUTO_ANSWER.with_borrow_mut(|a| *a = None);
    let shop = home().join("shop").to_string_lossy().into_owned();
    std::fs::create_dir_all(&shop).unwrap();
    t.check("la app está en inglés", lang::current() == Lang::En);
    t.until("la ventana se dibuja", || t.view().width() > 200 && t.view().session().with(|t| t.cursor_x() > 0)).await;
    t.app.reload(Config::parse(COMMON));
    let mut main = Vec::new();
    titles(ui::main_menu(&t.app.config()).upcast_ref(), &mut main);
    t.clean("menú principal", main, &["New tab", "Open configuration", "Tab bar", "Pin or unpin", "About antTerm", "Quit"]);
    t.app.perform("tab_position:left");
    t.app.perform("tab_position:top");
    let created = std::fs::read_to_string(Config::default_path()).unwrap_or_default();
    t.check("la configuración nueva, en inglés", created.starts_with("# antTerm configuration. Format") && created.contains("\n# tab-position = top\ntab-position = top\n"));
    std::fs::remove_file(Config::default_path()).ok();
    t.app.start_history();
    t.app.perform("show_history");
    let h = t.app.history.borrow().clone().expect("sin histórico");
    t.until("histórico vacío", || !h.busy.get()).await;
    t.english("histórico vacío", &h.win, &["History", "No closed tabs yet"]);
    t.picture(&h.win, "historico-vacio").await;
    h.win.close();

    cards_and_questions(t).await;
    bar(t).await;
    others(t, &shop).await;
    panel(t, &shop).await;

    let w = t.fresh_window("").await;
    w.show_notice(3);
    t.english("aviso de la última vez", &w.win, &["Reopen the 3 tabs from last time"]);
    t.dialog("errores de configuración", &["The configuration has errors", "OK"], || t.app.reload(Config::parse("font-size = x\nfont-family = Nofont\ntheme = nope\nkeybind = z\nfoo = 1\n"))).await;
    t.clean("problemas de configuración", t.app.problems(), &["Nofont"]);
    t.app.reload(Config::parse(COMMON));
}

/// Tarjetas, sus menús, el buscador y lo que se pregunta.
async fn cards_and_questions(t: &Test) {
    t.fresh_window("git-panel = hidden\n").await;
    let v = t.view();
    let done = |n: usize| cards::done(&v).len() >= n;
    v.send_text("clear\r");
    t.until("prompt", || v.session().with(|t| t.prompt_is_empty())).await;
    v.send_text("echo hello; false\r");
    t.until("tarjeta con error", || done(1)).await;
    v.send_text("sleep 9\r");
    pause(Duration::from_millis(500)).await;
    v.send_text("\x03");
    t.until("tarjeta interrumpida", || cards::done(&v).last().is_some_and(|c| cards::header(&v, c.card).contains("Interrupted"))).await;
    t.clean("cabeceras", cards::done(&v).iter().map(|c| cards::header(&v, c.card)).collect(), &["Interrupted"]);
    let Some(first) = cards::done(&v).first().copied() else { return };
    v.mouse_down(3, cards::at(&v, 3, first.top + 8), NONE);
    pause(Duration::from_millis(300)).await;
    t.english("menú de una tarjeta", &v, &["Copy command", "Repeat", "Paste"]);
    close_menus(v.upcast_ref());
    // El idioma de la app no llega al shell.
    v.send_text("clear; echo \"<${ANTTERM_LANGUAGE-none}|${LANG-none}>\"\r");
    // Si el sistema no define ninguna, el motor le da una al shell.
    let empty = ["LC_ALL", "LC_CTYPE"].iter().all(|k| std::env::var_os(k).is_none());
    let system = std::env::var("LANG").unwrap_or(if empty { "C.UTF-8" } else { "none" }.into());
    t.shows("el shell conserva el idioma del sistema", &format!("<none|{system}>")).await;
    t.app.perform("start_search");
    pause(Duration::from_millis(100)).await;
    t.english("ventana con el buscador", &t.app.current().unwrap().win, &["Find", "New tab", "Menu", "Git panel"]);
    v.end_search();
    t.shot("tarjetas").await;

    t.dialog("pegar", &["Paste multiple lines?", "Cancel", "Paste"], || {
        v.session().with(|t| t.feed(b"\x1b[?2004l"));
        v.paste("one\ntwo")
    }).await;
    v.send_text("sleep 60\r");
    // Recién creado, el proceso aún se llama como el shell.
    t.until("proceso en marcha", || v.session().is_busy() && v.session().foreground_name().as_deref() == Some("sleep")).await;
    t.dialog("cerrar con un proceso", &["Close?", "“sleep” is still running"], || t.app.perform("close_surface")).await;
    v.send_text("\x03");
    let w = t.app.current().unwrap();
    v.session().with(|t| t.feed(b"\r\n"));
    t.dialog("aviso", &["OK"], || ui::alert(Some(w.win.upcast_ref()), t!("app.pin_not_opened"), t!("app.pin_kept"))).await;
}

/// Una fijada y un grupo en la barra vertical, a su ancho mínimo.
async fn bar(t: &Test) {
    let w = t.fresh_window(&format!("tab-position = left\ntab-bar-width = {BAR}\n")).await;
    let pinned = t.tab();
    w.rename(&pinned, "server");
    w.set_pinned(&pinned, true);
    let old = t.view();
    t.app.perform("new_tab");
    t.until("otra pestaña", || t.view() != old && t.view().session().with(|t| t.cursor_x() > 0)).await;
    let tab = t.tab();
    w.new_group(&tab, None);
    pause(Duration::from_millis(200)).await;
    w.bar.end_rename(true);
    let names: Vec<_> = w.groups().into_iter().map(|g| g.name).collect();
    t.check(&format!("el grupo nace en inglés: {names:?}"), names == ["Group"]);
    t.until("la barra, a su ancho mínimo", || w.bar.root.width() == BAR).await;
    t.english("barra de pestañas", &w.bar.root, &["PINNED", "Group", "New tab"]);
    t.shot("barra").await;
    let list = w.bar.root.child().and_then(|c| c.first_child()).unwrap();
    let middle = |r: gtk::graphene::Rect| ((r.x() + r.width() / 2.0) as f64, (r.y() + r.height() / 2.0) as f64);
    for (what, at, expected) in [
        ("menú de una pestaña", w.bar.spot(&tab, &list).map(|s| s.0), &["Rename…", "Color", "None", "Move to group", "New group…", "Remove from group", "Pin tab"][..]),
        ("menú de un grupo", w.bar.group_spot("Group", &list), &["Collapse", "Ungroup", "Close its tabs"]),
    ] {
        let Some((x, y)) = at.map(middle) else { t.check(what, false); continue };
        w.bar.press(3, 1, x, y);
        pause(Duration::from_millis(300)).await;
        t.english(what, &w.outer, expected);
        close_menus(w.outer.upcast_ref())
    }
    t.dialog("cerrar una fijada", &["Close the pinned tab “server”?"], || w.close_tab(&pinned)).await;
    w.set_group(&pinned, Some("Group"));
    t.dialog("cerrar un grupo", &["in “Group”?", "Pinned tabs will no longer open"], || w.close_group("Group")).await;
}
fn close_menus(w: &gtk::Widget) {
    let mut next = w.first_child();
    while let Some(w) = next {
        next = w.next_sibling();
        if let Some(p) = w.downcast_ref::<gtk::Popover>() {
            p.popdown()
        }
    }
}

/// Tareas, histórico y Acerca de.
async fn others(t: &Test, shop: &str) {
    let w = t.fresh_window("git-panel = hidden\n").await;
    std::fs::write(format!("{shop}/Makefile"), "hello: ## Says hello\n\t@echo hi\n").unwrap();
    for (name, expected) in [("tareas", "Tasks in"), ("tareas-vacio", "No tasks in this folder")] {
        t.view().send_text(&format!("cd {shop}\r"));
        t.until("en la carpeta", || t.view().session().working_directory().as_deref() == Some(shop)).await;
        t.app.perform("show_tasks");
        let x = t.app.tasks.borrow().clone().unwrap();
        t.until("lista de tareas", || !x.busy.get()).await;
        pause(Duration::from_millis(200)).await;
        t.english(name, &x.win, &[expected, "Run", "Ctrl+Enter", "Search for a task"]);
        t.picture(&x.win, name).await;
        x.win.close();
        let _ = std::fs::remove_file(format!("{shop}/Makefile"));
    }

    t.app.perform("new_split:right");
    t.until("dos paneles", || t.tab().panes().len() == 2 && t.view().session().with(|t| t.cursor_x() > 0)).await;
    // El histórico solo guarda las pestañas que se han usado.
    t.view().send_text("echo used\r");
    t.until("pestaña usada", || t.view().session().used()).await;
    let old = t.tab();
    t.app.perform("new_tab");
    t.until("otra pestaña", || !Rc::ptr_eq(&t.tab(), &old)).await;
    w.remove(&old);
    t.app.perform("show_history");
    let h = t.app.history.borrow().clone().expect("sin histórico");
    t.until("una cerrada", || !h.busy.get() && !h.rows.borrow().is_empty()).await;
    pause(Duration::from_millis(300)).await;
    t.english("histórico", &h.win, &["Today", "2 panes", "Clear history…", "Delete", "Reopen"]);
    t.picture(&h.win, "historico").await;
    t.dialog("vaciar", &["Clear the history?", "Clear"], || h.ask_clear()).await;
    h.win.close();
    w.win.present();
    t.dialog("Acerca de", &["A terminal for development, from the antOs and antFlow family."], || t.app.gtk.activate_action("about", None)).await;
}

/// Las secciones del panel Git, al ancho de siempre y al mínimo.
async fn panel(t: &Test, shop: &str) {
    let base = home().to_string_lossy().into_owned();
    sh(&format!(
        "cd '{shop}'
export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Ana GIT_AUTHOR_EMAIL=a@example.com GIT_COMMITTER_NAME=Ana GIT_COMMITTER_EMAIL=a@example.com
c() {{ echo \"$1\" >> \"$2\"; git add -A; GIT_AUTHOR_DATE=\"$3\" GIT_COMMITTER_DATE=\"$3\" git commit -qm \"$1\"; }}
now=$(date +%s)
git init -q -b main; git config user.name Ana; git config user.email a@example.com
c 'First version' a.txt \"@$((now - 800 * 86400)) +0000\"; c 'Add prices' a.txt \"@$((now - 40 * 86400)) +0000\"
git switch -qc cart; c 'Add cart' b.txt \"@$((now - 9 * 86400)) +0000\"; c 'Add totals' b.txt \"@$((now - 7300)) +0000\"; c 'Fix totals' b.txt \"@$now +0000\"
git switch -q main; c 'Fix price' c.txt \"@$((now - 2 * 86400)) +0000\"; git switch -qc clash; c 'Clash' b.txt \"@$now +0000\"
git switch -q cart; echo x >> b.txt; git add b.txt; echo y >> a.txt; echo z > new.txt
found='{{\"number\":12,\"title\":\"Cart\",\"state\":\"OPEN\",\"url\":\"https://github.com/ana/shop/pull/12\",\"isDraft\":true,\"baseRefName\":\"main\",\"reviewDecision\":\"CHANGES_REQUESTED\",\"statusCheckRollup\":[{{\"conclusion\":\"SUCCESS\",\"status\":\"COMPLETED\"}},{{\"conclusion\":\"FAILURE\",\"status\":\"COMPLETED\"}},{{\"status\":\"IN_PROGRESS\"}}]}}'
printf '#!/bin/sh\\necho '\"'%s'\"'\\n' \"$found\" > '{base}/gh'
printf '#!/bin/sh\\necho no pull requests found for branch >&2; exit 1\\n' > '{base}/gh-none'
chmod +x '{base}/gh' '{base}/gh-none'"
    ));
    let w = t.fresh_window("").await;
    let p = t.tab().panel.clone();
    w.perform("toggle_git_panel", "");
    t.until("panel sin repositorio", || p.root.is_mapped()).await;
    t.english("panel sin repositorio", &p.root, &["No Git repository", "Use “cd”"]);
    t.shot("git-sin-repo").await;

    for (name, width) in [("ancho", 460), ("estrecho", PANEL)] {
        t.fresh_window(&format!("git-panel-width = {width}\n")).await;
        sh(&format!("cd '{shop}'; git remote remove origin 2> /dev/null || true"));
        t.view().send_text(&format!("cd {shop}\r"));
        let p = t.tab().panel.clone();
        t.until("el panel aparece", || t.tab().is_shown() && p.is_idle() && p.snapshot().commits.len() >= 4).await;
        let fits = |what: &str| t.check(&format!("{what}: el panel mide {width} ({})", p.root.width()), p.root.width() == width || width == PANEL && p.root.width() <= PANEL_NEEDS);
        p.select(&[&p.snapshot().commits[0].id]);
        pause(Duration::from_millis(300)).await;
        t.english("grafo", &p.root, &["From", "at ", "3 own commits · 1 behind", "Update ▾", "Current branch and its base ▾", "now", "2 h ago", "1 wk ago", "1 mo ago", "1 selected", "Ctrl-click", "Choose base", "Compare with", "Rebase onto main…"]);
        t.shot(&format!("git-grafo-{name}")).await;
        fits("grafo");
        p.perform("tab|changes");
        pause(Duration::from_millis(200)).await;
        t.english("cambios", &p.root, &["Changes (3)", "Staged (1)", "Unstaged (2)", "Unstage all", "Commit message", "Amend", "Ctrl+Enter"]);
        t.shot(&format!("git-cambios-{name}")).await;
        fits("cambios");
        p.perform("tab|pr");
        t.english("PR sin servicio web", &p.root, &["The remote isn’t a recognized web service"]);
        fits("PR sin servicio web");
        sh(&format!("cd '{shop}'; git remote add origin https://github.com/ana/shop.git"));
        for (file, state, expected) in [
            ("", "sin-gh", &["the “gh” tool", "Create in browser"][..]),
            ("gh", "abierta", &["Cart #12", "Draft · into main", "Changes requested", "1 failed", "1 in progress", "1 passed", "Open on GitHub", "Refresh"]),
            ("gh-none", "nueva", &["New PR: cart → main", "Title", "Draft", "Create PR…"]),
        ] {
            pr::set_gh_path(Some(format!("{base}/{file}")).filter(|_| !file.is_empty()));
            p.perform("refresh");
            p.perform("pr-reload");
            t.until(&format!("PR {state}"), || {
                let found = p.pr_state();
                p.is_idle() && p.snapshot().remote.is_some() && match state { "abierta" => matches!(found, PrState::Found(_)), "nueva" => found == PrState::None, _ => true }
            }).await;
            pause(Duration::from_millis(200)).await;
            t.english(&format!("PR {state}"), &p.root, expected);
            t.shot(&format!("git-pr-{state}-{name}")).await;
            fits(state)
        }
    }
    let p = t.tab().panel.clone();
    let commit = p.snapshot().commits[0].id.clone();
    for (what, order, expected) in [
        ("deshacer", "undo".to_string(), &["Undo the last commit?"][..]),
        ("revertir", format!("revert|{commit}"), &["New commits"]),
        ("ir a un commit", format!("detach|{commit}"), &["Go to"]),
        ("rebase", "rebase".into(), &["Rebase onto main?", "3 own commits"]),
        ("descartar", "discard|a.txt".into(), &["Discard the changes to “a.txt”?"]),
        ("papelera", "discard|new.txt".into(), &["Move “new.txt” to the Trash?"]),
        ("rama nueva", "branch".into(), &["New branch", "From cart", "Create"]),
    ] {
        t.dialog(what, expected, || p.perform(&order)).await
    }
    p.perform("tab|changes");
    p.perform("stage|a.txt");
    t.until("prepara", || p.is_idle() && p.snapshot().staged().len() == 2).await;
    p.type_message("Raise prices");
    p.perform("commit");
    t.until("crea el commit", || p.is_idle() && p.snapshot().commits[0].subject == "Raise prices").await;
    pause(Duration::from_millis(100)).await;
    t.english("aviso del commit", &p.root, &["Commit created."]);
    sh(&format!("cd '{shop}'; rm new.txt; export GIT_CONFIG_GLOBAL=/dev/null; git cherry-pick clash > /dev/null 2>&1 || true"));
    p.perform("refresh");
    t.until("conflicto", || p.is_idle() && p.snapshot().conflicts() == 1).await;
    pause(Duration::from_millis(200)).await;
    t.english("conflicto", &p.root, &["cherry-pick in progress · 1 in conflict", "Continue", "Skip", "Abort", "Mark as resolved"]);
    t.shot("git-conflicto").await;
    t.check("conflicto: el panel no crece", p.root.width() <= PANEL_NEEDS);
    t.dialog("abortar", &["Abort cherry-pick?"], || p.perform("resolve|abort")).await;
}
