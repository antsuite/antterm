//! Avisos y marca de la pestaña. Nunca se envía ninguno de verdad.
use super::*;
use crate::notifier::key;
use antterm_core::notify::{Mark, Notice};
use std::cell::RefCell;

async fn pause(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await
}
pub async fn notify(t: &Test) {
    let app = t.app.clone();
    let base = (*app.config()).clone();
    let (sent, gone, front) = (Rc::new(RefCell::new(Vec::<(Notice, u64)>::new())), Rc::new(RefCell::new(Vec::<u64>::new())), Rc::new(Cell::new(true)));
    let (s, g, f) = (sent.clone(), gone.clone(), front.clone());
    app.notifier.deliver.replace(Rc::new(move |_, n, p| s.borrow_mut().push((n.clone(), p))));
    app.notifier.withdraw.replace(Rc::new(move |_, p| g.borrow_mut().push(p)));
    // La última ventana abierta hace de activa: la virtual puede no estarlo.
    let a = Rc::downgrade(&app);
    app.notifier.is_front.replace(Rc::new(move |w| f.get() && a.upgrade().and_then(|a| a.windows.borrow().last().cloned()).is_some_and(|l| l.win == *w)));
    let count = || sent.borrow().len();
    let last = || sent.borrow().last().cloned().unwrap_or((Notice { title: String::new(), body: String::new(), mark: Mark::Asked }, 0));

    app.reload(Config::parse("command-notifications-after = 1\nconfirm-close-surface = false\ngit-panel = hidden\ncursor-style-blink = false"));
    let w = app.current().unwrap();
    let new = |action: &'static str| {
        let old = t.view();
        app.perform(action);
        async move { t.until("shell listo", || t.view() != old && t.view().session().with(|t| t.cursor_x() > 0)).await }
    };
    new("new_tab").await;
    let a = t.tab();
    new("new_tab").await;
    let (b, v) = (t.tab(), t.view());
    w.rename(&b, "b");
    v.send_text("sleep 1.1; echo fi''n\r");
    t.shows("acaba a la vista", "\nfin").await;
    pause(300).await;
    t.check("lo que se mira no avisa", count() == 0 && b.mark.get().is_none());

    v.send_text("sleep 1.1; false\r");
    w.select(&a);
    t.until("en otra pestaña, avisa", || count() == 1).await;
    let (n, pane) = last();
    t.check("dice que falló, cuánto y dónde", n.title == "✗ sleep 1.1; false" && n.body.starts_with("Falló (1) · 1 s · b · ") && pane == v.id() && b.mark.get() == Some(Mark::Failed));
    a.set_mark(Some(Mark::Done));
    t.shot("avisos-arriba").await;
    app.perform("tab_position:left");
    t.shot("avisos-vertical").await;
    app.perform("tab_position:top");
    a.set_mark(None);
    w.select(&b);
    t.until("mirarla quita la marca y retira el aviso", || b.mark.get().is_none() && *gone.borrow() == [v.id()]).await;

    front.set(false);
    v.send_text("sleep 1.1\r");
    t.until("con otra app delante, avisa", || count() == 2 && b.mark.get() == Some(Mark::Done)).await;
    front.set(true);
    app.notifier.seen(&app, &b);
    t.check("al volver se quita", b.mark.get().is_none() && gone.borrow().len() == 2);

    // Pulsar el aviso
    new("new_split:right").await;
    let other = t.view();
    v.send_text("sleep 1.1\r");
    w.select(&a);
    t.until("avisa el panel de la izquierda", || count() == 3).await;
    new("new_window").await;
    let second = app.windows.borrow().last().cloned().unwrap();
    app.gtk.activate_action("show-pane", Some(&key(last().1).to_variant()));
    t.until("pulsarlo lleva a su pestaña y su panel", || w.current().is_some_and(|c| Rc::ptr_eq(&c, &b)) && b.active() == v).await;
    for gone in ["1-1", "", "x-y"] {
        app.gtk.activate_action("show-pane", Some(&gone.to_variant()))
    }
    t.check("y si ya no existe, no pasa nada", b.active() == v);
    second.force_close();
    t.until("al volver a su ventana se quita", || {
        app.notifier.seen(&app, &b);
        b.mark.get().is_none()
    })
    .await;

    // Programas
    v.send_text("sleep 0.4; for i in {1..20}; do printf '\\e]9;n%s\\a' $i; done\r");
    w.select(&a);
    t.until("un programa pide un aviso", || count() == 4).await;
    t.check("el primero, al momento", last().0 == Notice { title: "b".into(), body: "n1".into(), mark: Mark::Asked } && b.mark.get() == Some(Mark::Asked));
    pause(1000).await;
    t.check("los demás esperan", count() == 4);
    t.until("y sale solo el último", || count() == 5).await;
    t.check("con su texto", last().0.body == "n20");
    v.send_text("printf '\\e]777;notify;T;tarde\\a'\r");
    pause(500).await;
    t.check("en espera", count() == 5);
    let on = (*app.config()).clone();
    let off = "command-notifications = false\nprogram-notifications = false\nconfirm-close-surface = false";
    app.reload(Config::parse(off));
    t.check("desactivarlos quita las marcas", b.mark.get().is_none());
    pause(5000).await;
    t.check("y lo que esperaba no sale", count() == 5);
    app.reload(on);
    v.send_text("printf '\\e]9;y\\a'\r");
    t.until("al activarlos vuelven", || count() == 6).await;
    sent.borrow_mut().pop();
    v.send_text("printf '\\e]9;tarde\\a'\r");
    pause(500).await;
    t.check("de nuevo en espera", count() == 5);
    b.close(&v);
    t.check("cerrar el panel retira su aviso", gone.borrow().last() == Some(&pane));
    app.reload(Config::parse(off));
    b.set_mark(None);
    other.send_text("printf '\\e]9;x\\a'; sleep 1.1\r");
    pause(5300).await;
    t.check("ni lo pendiente ni lo desactivado avisan", count() == 5 && b.mark.get().is_none());
    app.reload(base);
    w.remove(&b);
    w.remove(&a)
}
