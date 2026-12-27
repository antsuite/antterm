//! Tareas del proyecto: la lista y dónde se lanzan.
use super::*;
use crate::tasks::Tasks;
use antterm_core::Config;

pub async fn tasks(t: &Test) {
    let old = t.app.config();
    let root = std::env::temp_dir().join(format!("ant-obra-{}", std::process::id()));
    for (p, text) in [
        ("Makefile", "saluda: ## Dice hola\n\t@echo hola-de-$(notdir $(CURDIR))\nespera:\n\t@sleep 30\n"), ("justfile", "publica destino:\n    x\n"),
        ("web/Makefile", "web:\n\t@echo soy-$(notdir $(CURDIR))\n"), ("vacia/x", ""),
    ] {
        std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
        std::fs::write(root.join(p), text).unwrap()
    }
    // En el contenedor no hay `make`; los shells de inicio rehacen el PATH.
    let bin = home().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let make = "#!/bin/sh\n[ \"$1\" = -C ] && { cd \"$2\"; shift 2; }\ncase $1 in saluda) echo \"hola-de-${PWD##*/}\";; web) echo \"soy-${PWD##*/}\";; espera) sleep 30;; esac\n";
    std::fs::write(bin.join("make"), make).unwrap();
    std::fs::write(home().join(".bash_profile"), "PATH=~/bin:$PATH\nPS1='$ '\n").unwrap();
    std::fs::set_permissions(bin.join("make"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    t.app.reload(Config::parse("confirm-close-surface = false\ngit-panel = hidden\ncommand-cards = true"));
    let dir = root.canonicalize().unwrap().to_str().unwrap().to_string();
    let folder = root.file_name().unwrap().to_str().unwrap().to_string();
    let hello = format!("\nhola-de-{folder}");
    let w = t.app.current().unwrap();
    let count = || w.tabs.borrow().len();
    let ready = |v: &TerminalView| v.session().with(|t| t.prompt_is_empty());
    let says = |v: &TerminalView, s: &str| v.session().with(|t| t.screen_text()).contains(s);
    t.app.perform("new_tab");
    t.until("prompt con tarjetas", || ready(&t.view())).await;
    let (first, pane) = (t.tab(), t.view());
    pane.send_text(&format!("cd {dir}; clear\r"));
    t.until("en la carpeta", || pane.session().working_directory().as_deref() == Some(&dir) && ready(&pane)).await;
    let open = async || {
        t.app.perform("show_tasks");
        let x: Rc<Tasks> = t.app.tasks.borrow().clone().unwrap();
        t.until("lista", || !x.busy.get()).await;
        x
    };
    let names = |x: &Tasks| x.rows.borrow().iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    let before = count();

    let x = open().await;
    t.check("las del proyecto, en orden", names(&x) == ["saluda", "espera", "publica", "web"]);
    t.check("la primera elegida, con su comando a la vista", x.current().is_some_and(|c| c.detail == "Dice hola") && x.command.text() == "make saluda");
    glib::timeout_future(Duration::from_millis(400)).await;
    let picture = |x: &Tasks, name: &str| {
        let (p, s) = (gtk::WidgetPaintable::new(Some(&x.win)), gtk::Snapshot::new());
        p.snapshot(&s, x.win.width() as f64, x.win.height() as f64);
        let texture = s.to_node().and_then(|n| Some(x.win.native()?.renderer()?.render_texture(n, None)));
        t.check(&format!("captura {name}"), texture.is_some_and(|x| x.save_to_png(format!("{}/{name}.png", t.dir)).is_ok()))
    };
    picture(&x, "t1-tareas");
    x.entry.set_text("web");
    t.check("busca", names(&x) == ["web"] && x.command.text() == "make -C web web");
    x.entry.set_text("nada");
    t.check("sin coincidencias no hay nada elegido", names(&x).is_empty() && x.current().is_none() && x.command.text().is_empty());
    x.entry.set_text("");
    x.run(false);
    t.until("se ejecuta en el panel", || says(&pane, &hello)).await;
    t.check("sin abrir otra pestaña, y la lista se quita de en medio", count() == before && t.view() == pane && !x.win.is_visible());
    t.until("con el foco en el terminal", || pane.is_focus() && ready(&pane)).await;
    let x = open().await;
    x.entry.set_text("web");
    x.run(false);
    t.until("la de otra carpeta", || says(&pane, "\nsoy-web") && ready(&pane)).await;
    t.check("sin cambiar de sitio", pane.session().working_directory().as_deref() == Some(&dir));
    let x = open().await;
    t.check("las recientes, delante", names(&x) == ["web", "saluda", "espera", "publica"]);
    x.entry.set_text("publica");
    x.run(false);
    t.until("con parámetros solo se escribe", || says(&pane, "just publica")).await;
    t.check("sin ejecutar", !ready(&pane) && !pane.session().is_busy());

    let x = open().await;
    x.entry.set_text("saluda");
    x.run(false);
    t.until("con algo escrito, en otra pestaña", || t.view() != pane && says(&t.view(), &hello)).await;
    t.check("en la misma carpeta", count() == before + 1 && t.view().session().working_directory().as_deref() == Some(&dir));
    t.check("y lo escrito sigue igual", says(&pane, "just publica") && !says(&pane, "just publica make"));
    w.remove(&t.tab());
    w.select(&first);
    pane.send_text("\x15");
    t.until("prompt vacío", || ready(&pane)).await;
    let x = open().await;
    x.entry.set_text("saluda");
    x.run(true);
    t.until("pedida en otra, en otra", || t.view() != pane && says(&t.view(), &hello)).await;
    w.remove(&t.tab());
    w.select(&first);
    let x = open().await;
    x.entry.set_text("espera");
    x.run(false);
    t.until("en marcha", || pane.session().is_busy()).await;
    let x = open().await;
    x.entry.set_text("saluda");
    x.run(false);
    t.until("con un programa en marcha, en otra", || t.view() != pane && says(&t.view(), &hello)).await;
    t.check("el programa sigue", pane.session().is_busy());
    w.remove(&t.tab());
    w.select(&first);
    pane.send_text("\x03");
    t.until("prompt otra vez", || ready(&pane)).await;
    // La carpeta del panel cambia con la lista abierta.
    let x = open().await;
    x.entry.set_text("saluda");
    pane.send_text("cd /usr\r");
    t.until("en otra carpeta", || pane.session().working_directory().as_deref() == Some("/usr") && ready(&pane)).await;
    x.run(false);
    t.until("se lanza donde se leyó", || t.view() != pane && says(&t.view(), &hello)).await;
    // Y si su pestaña se cierra, también.
    w.select(&first);
    pane.send_text(&format!("cd {dir}\r"));
    t.until("de vuelta", || pane.session().working_directory().as_deref() == Some(&dir)).await;
    let x = open().await;
    x.entry.set_text("saluda");
    w.remove(&first);
    let other = t.view();
    x.run(false);
    t.until("con el panel cerrado, en una nueva", || t.view() != other && says(&t.view(), &hello)).await;

    let v = t.view();
    t.until("prompt nuevo", || ready(&v)).await;
    v.send_text("cd vacia\r");
    t.until("en la vacía", || v.session().working_directory().is_some_and(|d| d.ends_with("/vacia"))).await;
    for f in ["Makefile", "justfile"] {
        std::fs::remove_file(root.join(f)).unwrap()
    }
    let x = open().await;
    t.check("sin tareas lo dice", names(&x).is_empty() && x.command.text().is_empty());
    picture(&x, "t2-vacio");
    x.win.close();
    while count() >= before {
        w.remove(&t.tab())
    }
    let _ = std::fs::remove_dir_all(&root);
    t.app.reload((*old).clone())
}
