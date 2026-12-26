//! Ventana del histórico. Lee y busca en segundo plano.
use crate::draw::rgba;
use crate::window::Window;
use crate::{ui, App};
use antterm_core::history::{day_label, short_directory, time_label, unix_now, Entry};
use antterm_core::{cell, snapshot};
use gtk::{gdk, gio, glib, pango, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

#[derive(Clone)]
pub struct Row {
    pub entry: Entry,
    /// La línea donde apareció lo buscado.
    pub found: Option<String>,
    pub day: String,
}
pub struct History {
    pub win: gtk::Window,
    pub entry: gtk::SearchEntry,
    list: gtk::ListBox,
    pub preview: gtk::TextView,
    stack: gtk::Stack,
    message: gtk::Label,
    buttons: [gtk::Button; 3],
    pub rows: RefCell<Vec<Row>>,
    /// Cambian con cada búsqueda y cada vista previa: lo que llega de una anterior se descarta.
    search: Cell<u32>,
    look: Cell<u32>,
    pub busy: Cell<bool>,
    /// Se pulsó Intro antes de que acabara la búsqueda.
    opens: Cell<bool>,
    /// La ventana desde la que se pidió: ahí se reabre.
    origin: RefCell<Weak<Window>>,
    app: Weak<App>,
}
fn name(e: &Entry) -> String {
    let folder = e.panes.first().and_then(|p| p.directory.as_deref()).map(short_directory);
    e.name.clone().or(folder).unwrap_or_else(|| e.title.clone())
}
fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    if !class.is_empty() {
        l.add_css_class(class)
    }
    l
}
impl History {
    pub fn new(app: &Rc<App>) -> Rc<History> {
        let win = gtk::Window::builder().title("Histórico").css_classes(["antterm", "ant-history"]).default_width(860).default_height(540).build();
        let entry = gtk::SearchEntry::builder().placeholder_text("Buscar en nombres, carpetas y contenido").search_delay(150).hexpand(true).build();
        entry.update_property(&[gtk::accessible::Property::Label("Buscar en el histórico")]);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).activate_on_single_click(false).build();
        list.update_property(&[gtk::accessible::Property::Label("Pestañas cerradas")]);
        let preview = gtk::TextView::builder().editable(false).cursor_visible(false).monospace(true).left_margin(10).right_margin(10).top_margin(8).bottom_margin(8).build();
        preview.update_property(&[gtk::accessible::Property::Label("Vista previa")]);
        let side = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).width_request(290).build();
        let both = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        both.append(&side);
        both.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        both.append(&gtk::ScrolledWindow::builder().child(&preview).hexpand(true).build());
        let message = gtk::Label::builder().css_classes(["dim-label"]).build();
        let stack = gtk::Stack::builder().vexpand(true).build();
        stack.add_named(&both, Some("lista"));
        stack.add_named(&message, Some("vacío"));
        let button = |text: &str| gtk::Button::with_label(text);
        let buttons = [button("Vaciar histórico…"), button("Borrar"), button("Reabrir")];
        buttons[2].add_css_class("suggested-action");
        let (top, foot, all) = (gtk::Box::new(gtk::Orientation::Horizontal, 0), gtk::Box::new(gtk::Orientation::Horizontal, 8), gtk::Box::new(gtk::Orientation::Vertical, 0));
        for (b, m) in [(&top, 8), (&foot, 10)] {
            b.set_margin_top(m);
            b.set_margin_bottom(m);
            b.set_margin_start(m);
            b.set_margin_end(m)
        }
        top.append(&entry);
        ui::compose(&entry);
        foot.append(&buttons[0]);
        foot.append(&gtk::Box::builder().hexpand(true).build());
        foot.append(&buttons[1]);
        foot.append(&buttons[2]);
        all.append(&top);
        all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        all.append(&stack);
        all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        all.append(&foot);
        win.set_child(Some(&all));

        let h = Rc::new(History {
            win, entry, list, preview, stack, message, buttons, rows: RefCell::default(), search: Cell::default(), look: Cell::default(), busy: Cell::default(), opens: Cell::default(), origin: RefCell::default(), app: Rc::downgrade(app),
        });
        let on = |f: fn(&Rc<History>)| {
            let me = Rc::downgrade(&h);
            move || me.upgrade().iter().for_each(f)
        };
        let (a, b, c, d, e, g) = (on(|h| h.reload()), on(|h| h.look()), on(|h| h.reopen()), on(|h| h.ask_clear()), on(|h| h.delete()), on(|h| h.reopen()));
        // La búsqueda espera a que se deje de escribir; lo que hay en la lista ya no es lo buscado.
        let me = Rc::downgrade(&h);
        h.entry.connect_changed(move |_| {
            if let Some(h) = me.upgrade() {
                h.busy.set(true);
                h.opens.set(false)
            }
        });
        h.entry.connect_search_changed(move |_| a());
        h.list.connect_row_selected(move |_, _| b());
        h.list.connect_row_activated(move |_, _| c());
        h.buttons[0].connect_clicked(move |_| d());
        h.buttons[1].connect_clicked(move |_| e());
        h.buttons[2].connect_clicked(move |_| g());
        // El día, encima de su primera pestaña.
        let me = Rc::downgrade(&h);
        h.list.set_header_func(move |r, _| {
            let Some(h) = me.upgrade() else { return };
            let (rows, i) = (h.rows.borrow(), r.index() as usize);
            let day = |i: usize| rows.get(i).map(|r| r.day.clone());
            let new = i == 0 || day(i) != day(i - 1);
            r.set_header(day(i).filter(|_| new).map(|d| {
                let mut c = d.chars();
                label(&c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()), "day")
            }).as_ref())
        });
        // Las flechas e Intro funcionan también mientras se escribe en el buscador.
        let (me, k) = (Rc::downgrade(&h), gtk::EventControllerKey::new());
        k.set_propagation_phase(gtk::PropagationPhase::Capture);
        k.connect_key_pressed(move |_, key, _, mods| {
            let Some(h) = me.upgrade().filter(|_| !mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)) else { return glib::Propagation::Proceed };
            let focus = GtkWindowExt::focus(&h.win);
            let typing = focus.as_ref().is_some_and(|f| f.is_ancestor(&h.entry));
            let button = focus.is_some_and(|f| f.is::<gtk::Button>());
            match key {
                gdk::Key::Escape if h.entry.text().is_empty() => h.win.close(),
                gdk::Key::Escape => h.entry.set_text(""),
                gdk::Key::Down if typing => h.step(1),
                gdk::Key::Up if typing => h.step(-1),
                gdk::Key::Return | gdk::Key::KP_Enter if !button => h.enter(),
                gdk::Key::Delete if !typing && !button => h.delete(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        h.win.add_controller(k);
        h
    }
    pub fn show(self: &Rc<Self>, over: Option<Rc<Window>>) {
        self.win.set_transient_for(over.as_ref().map(|w| &w.win));
        self.origin.replace(over.as_ref().map(Rc::downgrade).unwrap_or_default());
        self.win.set_destroy_with_parent(true);
        self.reload();
        self.win.present();
        self.entry.grab_focus();
    }
    /// Lee la lista y, si se busca algo, recorre las entradas de la más reciente a la más antigua.
    pub fn reload(self: &Rc<Self>) {
        let Some(store) = self.app.upgrade().and_then(|a| a.recorder.store()) else { return };
        let turn = self.search.get().wrapping_add(1);
        self.search.set(turn);
        self.busy.set(true);
        let (me, q) = (Rc::downgrade(self), self.entry.text().trim().to_string());
        glib::spawn_future_local(async move {
            let s = store.clone();
            let mut all = gio::spawn_blocking(move || s.closed()).await.unwrap_or_default();
            all.sort_by_key(|e| std::cmp::Reverse(e.closed));
            let (now, empty) = (unix_now(), all.is_empty());
            let row = |entry: Entry, found| Row { day: day_label(entry.closed.unwrap_or(entry.updated), now), entry, found };
            let mut rows = Vec::new();
            if q.is_empty() {
                rows.extend(all.into_iter().map(|e| row(e, None)))
            } else {
                for part in all.chunks(8) {
                    let (s, q, part) = (store.clone(), q.clone(), part.to_vec());
                    let found = gio::spawn_blocking(move || part.into_iter().filter_map(|e| s.find(&e.id, &q).map(|f| (e, f))).collect::<Vec<_>>()).await.unwrap_or_default();
                    let Some(h) = me.upgrade().filter(|h| h.search.get() == turn) else { return };
                    if !found.is_empty() {
                        rows.extend(found.into_iter().map(|(e, f)| row(e, Some(f.trim().to_string()))));
                        h.fill(rows.clone(), empty, false)
                    }
                }
            }
            if let Some(h) = me.upgrade().filter(|h| h.search.get() == turn) {
                h.busy.set(false);
                h.fill(rows, empty, true);
                if h.opens.take() {
                    h.reopen()
                }
            }
        });
    }
    fn fill(self: &Rc<Self>, rows: Vec<Row>, empty: bool, done: bool) {
        let old = self.selected();
        let at = self.list.selected_row().map_or(0, |r| r.index() as usize);
        // Con la lista en el foco, este vuelve a la fila que quede elegida.
        let focused = GtkWindowExt::focus(&self.win).is_some_and(|f| f.is_ancestor(&self.list));
        self.rows.replace(Vec::new());
        self.list.remove_all();
        for r in &rows {
            self.list.append(&self.row(r))
        }
        let pick = rows.iter().position(|r| Some(&r.entry.id) == old.as_ref()).unwrap_or(at.min(rows.len().saturating_sub(1)));
        let none = rows.is_empty();
        self.rows.replace(rows);
        self.list.invalidate_headers();
        self.stack.set_visible_child_name(if none { "vacío" } else { "lista" });
        self.message.set_label(if empty { "Aún no hay pestañas cerradas" } else if done { "Nada coincide con la búsqueda" } else { "Buscando…" });
        self.buttons[0].set_sensitive(!empty);
        self.buttons[1..].iter().for_each(|b| b.set_sensitive(!none));
        let row = self.list.row_at_index(pick as i32);
        self.list.select_row(row.as_ref());
        if let Some(r) = row.filter(|_| focused) {
            r.grab_focus();
        }
        if none {
            self.look()
        }
    }
    fn row(&self, r: &Row) -> gtk::ListBoxRow {
        let e = &r.entry;
        let b = gtk::Box::new(gtk::Orientation::Vertical, 1);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if e.pinned {
            let pin = ui::icon("pin");
            pin.update_property(&[gtk::accessible::Property::Label("Fijada")]);
            top.append(&pin)
        }
        let title = label(&name(e), "");
        title.set_hexpand(true);
        top.append(&title);
        top.append(&label(&time_label(e.closed.unwrap_or(e.updated)), "meta"));
        b.append(&top);
        let folder = e.panes.first().and_then(|p| p.directory.as_deref()).map(short_directory).filter(|_| e.name.is_some());
        let panes = (e.panes.len() > 1).then(|| format!("{} paneles", e.panes.len()));
        let detail: Vec<String> = [folder, e.panes.iter().find_map(|p| p.command.clone()), panes].into_iter().flatten().collect();
        if !detail.is_empty() {
            b.append(&label(&detail.join(" · ").replace('\n', " "), "meta"))
        }
        if let Some(f) = r.found.as_ref().filter(|f| **f != name(e)) {
            b.append(&label(&f.replace('\n', " "), "found"))
        }
        let row = gtk::ListBoxRow::builder().child(&b).build();
        if let Some(c) = e.color {
            row.add_css_class(&format!("tab-{}", c.id()))
        }
        row
    }
    pub fn selected(&self) -> Option<String> {
        let i = self.list.selected_row()?.index() as usize;
        self.rows.borrow().get(i).map(|r| r.entry.id.clone())
    }
    pub fn select(&self, i: usize) {
        self.list.select_row(self.list.row_at_index(i as i32).as_ref())
    }
    fn step(&self, d: i32) {
        let at = self.list.selected_row().map_or(0, |r| r.index() + d);
        if let Some(r) = self.list.row_at_index(at.clamp(0, (self.rows.borrow().len() as i32 - 1).max(0))) {
            self.list.select_row(Some(&r));
            // A la vista, sin quitar el foco al buscador.
            if let (Some(p), Some(a)) = (r.compute_bounds(&self.list), self.list.adjustment()) {
                a.clamp_page(p.y() as f64, (p.y() + p.height()) as f64)
            }
        }
    }
    /// Las últimas 2.000 líneas de cada panel.
    fn look(self: &Rc<Self>) {
        let turn = self.look.get().wrapping_add(1);
        self.look.set(turn);
        let Some(app) = self.app.upgrade() else { return };
        let (Some(id), Some(store)) = (self.selected(), app.recorder.store()) else { return self.preview.buffer().set_text("") };
        let colors = app.config().theme(ui::is_dark()).colors;
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let panes = gio::spawn_blocking(move || {
                let e = store.get(&id)?;
                Some(e.panes.iter().enumerate().map(|(i, p)| (p.directory.clone().unwrap_or_default(), snapshot::runs(&store.text(&id, i).unwrap_or_default(), &colors, 2000))).collect::<Vec<_>>())
            }).await.ok().flatten();
            let (Some(h), Some(panes)) = (me.upgrade().filter(|h| h.look.get() == turn), panes) else { return };
            let b = gtk::TextBuffer::new(None);
            let folder = gtk::TextTag::builder().name("carpeta").weight(700).scale(0.9).build();
            b.tag_table().add(&folder);
            for (i, (dir, runs)) in panes.iter().enumerate() {
                if panes.len() > 1 {
                    b.insert_with_tags(&mut b.end_iter(), &format!("{}{}\n", if i > 0 { "\n\n" } else { "" }, short_directory(dir)), &[&folder])
                }
                for r in runs {
                    let has = |f: u16| r.flags & f != 0;
                    let look = r.flags & (cell::BOLD | cell::FAINT | cell::ITALIC | cell::INVISIBLE | cell::STRIKE);
                    let name = format!("{:x}-{:x?}-{look:x}", r.fg, r.bg);
                    let tag = b.tag_table().lookup(&name).unwrap_or_else(|| {
                        let alpha = if has(cell::INVISIBLE) { 0.0 } else if has(cell::FAINT) { 0.6 } else { 1.0 };
                        let t = gtk::TextTag::builder().name(&name).foreground_rgba(&rgba(r.fg, alpha)).strikethrough(has(cell::STRIKE)).build();
                        if has(cell::BOLD) {
                            t.set_weight(700)
                        }
                        if has(cell::ITALIC) {
                            t.set_style(pango::Style::Italic)
                        }
                        if let Some(c) = r.bg {
                            t.set_background_rgba(Some(&rgba(c, 1.0)))
                        }
                        b.tag_table().add(&t);
                        t
                    });
                    b.insert_with_tags(&mut b.end_iter(), &r.text, &[&tag])
                }
            }
            h.preview.set_buffer(Some(&b));
            // Al final, como en el terminal, cuando ya tenga su tamaño.
            glib::timeout_future(Duration::from_millis(30)).await;
            if h.look.get() == turn {
                let end = b.create_mark(None, &b.end_iter(), false);
                h.preview.scroll_to_mark(&end, 0.0, true, 0.0, 1.0)
            }
        });
    }
    /// Intro abre lo que se busca, no lo que quedara elegido de antes.
    pub fn enter(self: &Rc<Self>) {
        if self.busy.get() { self.opens.set(true) } else { self.reopen() }
    }
    /// Se quita de en medio: queda por encima de la ventana del terminal.
    pub fn reopen(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let Some(id) = self.selected() else { return };
        let Some(e) = app.recorder.store().and_then(|s| s.reopenable(&id)) else { return self.reload() };
        let to = self.origin.borrow().upgrade().filter(|w| app.windows.borrow().iter().any(|x| Rc::ptr_eq(x, w)));
        self.win.close();
        app.reopen(vec![e], to)
    }
    pub fn delete(self: &Rc<Self>) {
        if let (Some(id), Some(app)) = (self.selected(), self.app.upgrade()) {
            app.recorder.delete(&id);
            app.warn_history();
            self.reload()
        }
    }
    pub fn ask_clear(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        ui::confirm(&self.entry, "¿Vaciar el histórico?", "Se borran todas las pestañas cerradas y su contenido. No se puede deshacer. Las abiertas no cambian.", "Vaciar", move || {
            if let Some((h, app)) = me.upgrade().and_then(|h| Some((h.clone(), h.app.upgrade()?))) {
                app.recorder.clear();
                app.warn_history();
                h.reload()
            }
        })
    }
}
