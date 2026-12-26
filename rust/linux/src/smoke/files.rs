//! Rutas de archivo, con un editor de mentira que apunta lo que recibe.
use super::*;

const CTRL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;
const NONE: gdk::ModifierType = gdk::ModifierType::empty();

fn script(p: &std::path::Path, s: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(p, s).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap()
}
pub async fn files(t: &Test) {
    let base = (*t.app.config()).clone();
    let (dir, log, fake) = (home().join("rutas"), home().join("abierto"), home().join("editor"));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for f in ["a.ts", "b.ts", "-x $(c).ts"] {
        std::fs::write(dir.join("src").join(f), "x").unwrap()
    }
    std::fs::write(dir.join("salida"), "src/a.ts:42:7 - error\nsrc/no.ts:1:1\nsrc/a.ts:42:9\nsrc/b.ts(3,4): error\n\"src/-x $(c).ts\", line 5\n").unwrap();
    script(&fake, &format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.n' && mv '{0}.n' '{0}'\n", log.display()));
    let settings = |editor: String| Config::parse(&format!("cursor-style-blink = false\nconfirm-close-surface = false\ngit-panel = hidden\nworking-directory = {}\neditor = {editor}", dir.display()));
    t.app.reload(settings(format!("{} {{file}} {{line}} {{column}}", fake.display())));
    let old = t.view();
    t.app.perform("new_window");
    t.until("rutas: ventana lista", || t.view() != old && t.view().session().with(|t| t.cards().any(|c| c.state == CardState::Writing))).await;
    let v = t.view();
    let file = |f: &str| dir.join("src").join(f);
    let opens = |f: &str, rest: &str| (format!("{}\n{rest}", file(f).display()), log.clone());
    let got = |(want, log): (String, std::path::PathBuf)| move || std::fs::read_to_string(&log).is_ok_and(|s| s == want);
    v.send_text(&format!("cd '{}'\r", dir.display()));
    t.until("rutas: en su carpeta", || v.directory().as_deref() == dir.to_str()).await;
    let count = || v.session().with(|t| t.cards().filter(|c| c.state == CardState::Done).count());
    let n = count();
    v.send_text("cat salida; false\r");
    t.until("rutas: un comando con errores", || count() == n + 1).await;
    let id = v.session().with(|t| t.cards().rev().find(|c| c.state == CardState::Done).unwrap().id);
    t.until("la cabecera dice cuántos sitios señala", || v.session().with(|t| t.card_summary(id)).is_some_and(|s| s.contains("3 ubicaciones"))).await;
    let at = |s: &str, col: usize| {
        let y = v.session().with(|t| t.layout().rows.iter().find(|r| t.line(r.line).is_some_and(|l| l.text().contains(s))).map_or(0, |r| r.y));
        let (f, c) = (v.font(), v.config());
        (c.padding_x + (col as f64 + 0.5) * f.cw as f64 / f.scale, c.padding_y + (y as f64 + f.ch as f64 / 2.0) / f.scale)
    };
    v.pointer_moved(Some(at("a.ts:42:7", 3)), CTRL);
    t.until("con Ctrl se reconoce y existe", || v.on_file() && v.has_hand()).await;
    t.shot("rutas-subrayada").await;
    v.mouse_down(1, at("a.ts:42:7", 3), CTRL);
    t.until("Ctrl+clic la abre en su línea", got(opens("a.ts", "42\n7\n"))).await;
    v.pointer_moved(Some(at("no.ts", 3)), CTRL);
    pause(Duration::from_millis(300)).await;
    t.check("la que no existe no se subraya", !v.on_file() && !v.has_hand());
    v.pointer_moved(Some(at("a.ts:42:7", 3)), NONE);
    t.check("sin Ctrl, nada", !v.on_file());
    v.mouse_down(1, at("b.ts", 3), CTRL);
    t.until("sin pasar antes por encima también", got(opens("b.ts", "3\n4\n"))).await;
    v.mouse_down(1, at("$(c)", 6), CTRL);
    t.until("un nombre raro llega entero", got(opens("-x $(c).ts", "5\n1\n"))).await;

    let is = |f: &str| v.chosen_error().is_some_and(|e| e.0 == file(f));
    t.app.perform("next_error");
    t.until("va al primer error", || is("a.ts")).await;
    t.shot("rutas-error").await;
    t.app.perform("next_error");
    t.app.perform("next_error");
    t.until("cada vez avanza uno, sin repetir línea", || is("-x $(c).ts")).await;
    t.app.perform("next_error");
    t.until("y da la vuelta", || is("a.ts")).await;
    t.app.perform("previous_error");
    t.app.perform("previous_error");
    t.until("retrocede", || is("b.ts")).await;
    v.send_text("echo hola\r");
    t.check("escribir lo deja", v.chosen_error().is_none());
    t.until("y se ejecuta", || count() == n + 2).await;

    // Borrar o repintar no deja el resaltado sobre otra cosa. Esperar al disco no puede deshacer lo que se escribe.
    v.send_text("clear\r");
    t.until("limpio", || !v.session().with(|t| t.screen_text().contains("no.ts"))).await;
    v.send_text("cat salida; sleep 1; printf '\\e[2J\\e[Hot''ra cosa\\n'; sleep 1; cat salida; false\r");
    let on = |s: &str| v.session().with(|t| t.screen_text().contains(s));
    t.until("sale la salida", || on("no.ts:1:1") && !on("otra cosa")).await;
    t.app.perform("previous_command");
    t.app.perform("next_error");
    t.until("se elige en un comando en marcha", || v.chosen_error().is_some()).await;
    t.until("al borrarse el texto se quita", || on("otra cosa") && v.chosen_error().is_none()).await;
    t.until("acaba", || on("no.ts:1:1") && v.session().with(|t| t.cards().next_back().is_some_and(|c| c.state == CardState::Writing))).await;
    t.app.perform("next_error");
    v.send_text("#");
    pause(Duration::from_millis(400)).await;
    t.check("una respuesta tardía no vuelve a elegirlo", v.chosen_error().is_none());
    v.send_text("\x15");
    script(&home().join("nvim"), "#!/bin/sh\necho \"abre $*\"; pwd; sleep 30\n");
    t.app.reload(settings(home().join("nvim").display().to_string()));
    v.mouse_down(1, at("a.ts:42:7", 3), CTRL);
    t.until("un editor de terminal abre un panel", || t.tab().panes().len() == 2 && t.view() != v).await;
    t.shows("en su línea", "abre +call cursor(42,7) ").await;
    t.shot("rutas-panel").await;
    t.app.perform("close_surface");
    t.until("se cierra", || t.tab().panes().len() == 1).await;
    let w = t.app.windows.borrow().iter().find(|w| w.current().is_some_and(|c| c.active() == v)).cloned();
    w.unwrap().force_close();
    t.until("rutas: vuelve a la ventana de antes", || t.app.windows.borrow().len() == 1 && t.view() == old).await;
    t.app.reload(base)
}
