//! Ventana de tareas del proyecto. Lee en segundo plano.
use crate::view::TerminalView;
use crate::window::Window;
use crate::{ui, App};
use antterm_core::history::short_directory;
use antterm_core::tasks::{find, matching, Task};
use gtk::{gdk, gio, glib, pango, prelude::*};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};

pub struct Tasks {
    pub win: gtk::Window,
    pub entry: gtk::SearchEntry,
    list: gtk::ListBox,
    stack: gtk::Stack,
    message: gtk::Label,
    pub command: gtk::Label,
    buttons: [gtk::Button; 2],
    all: RefCell<Vec<Task>>,
    /// Las que se enseñan, en orden.
    pub rows: RefCell<Vec<Task>>,
    pub busy: Cell<bool>,
    directory: String,
    /// El panel y la ventana desde los que se pidió.
    pane: glib::WeakRef<TerminalView>,
    origin: Weak<Window>,
    app: Weak<App>,
}
fn label(text: &str, class: &str, end: pango::EllipsizeMode) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).ellipsize(end).build();
    if !class.is_empty() {
        l.add_css_class(class)
    }
    l
}
impl Tasks {
    pub fn new(app: &Rc<App>, over: &Rc<Window>, pane: &TerminalView, directory: String) -> Rc<Tasks> {
        let title = format!("Tareas de {}", short_directory(&directory));
        let win = gtk::Window::builder().title(title).css_classes(["antterm", "ant-history"]).default_width(620).default_height(400).transient_for(&over.win).destroy_with_parent(true).build();
        let entry = gtk::SearchEntry::builder().placeholder_text("Buscar una tarea").hexpand(true).build();
        entry.update_property(&[gtk::accessible::Property::Label("Buscar una tarea")]);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).activate_on_single_click(false).build();
        list.update_property(&[gtk::accessible::Property::Label("Tareas")]);
        let message = gtk::Label::builder().css_classes(["dim-label"]).wrap(true).justify(gtk::Justification::Center).margin_start(20).margin_end(20).label("Buscando…").build();
        let stack = gtk::Stack::builder().vexpand(true).build();
        stack.add_named(&message, Some("vacío"));
        stack.add_named(&gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).build(), Some("lista"));
        let command = label("", "found", pango::EllipsizeMode::Middle);
        command.set_hexpand(true);
        let buttons = [gtk::Button::with_label("En otra pestaña"), gtk::Button::with_label("Ejecutar")];
        buttons[0].set_tooltip_text(Some("Ctrl+Intro"));
        buttons[1].set_tooltip_text(Some("Intro"));
        buttons[1].add_css_class("suggested-action");
        let (top, foot, all) = (gtk::Box::new(gtk::Orientation::Horizontal, 0), gtk::Box::new(gtk::Orientation::Horizontal, 8), gtk::Box::new(gtk::Orientation::Vertical, 0));
        for (b, m) in [(&top, 8), (&foot, 10)] {
            b.set_margin_top(m);
            b.set_margin_bottom(m);
            b.set_margin_start(m);
            b.set_margin_end(m)
        }
        top.append(&entry);
        ui::compose(&entry);
        foot.append(&command);
        buttons.iter().for_each(|b| foot.append(b));
        all.append(&top);
        all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        all.append(&stack);
        all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        all.append(&foot);
        win.set_child(Some(&all));

        let t = Rc::new(Tasks {
            win, entry, list, stack, message, command, buttons, all: RefCell::default(), rows: RefCell::default(), busy: Cell::default(), directory, pane: pane.downgrade(), origin: Rc::downgrade(over), app: Rc::downgrade(app),
        });
        let on = |f: fn(&Rc<Tasks>)| {
            let me = Rc::downgrade(&t);
            move || me.upgrade().iter().for_each(f)
        };
        let (a, b, c, d, e) = (on(|t| t.sort()), on(|t| t.look()), on(|t| t.run(false)), on(|t| t.run(true)), on(|t| t.run(false)));
        t.entry.connect_changed(move |_| a());
        t.list.connect_row_selected(move |_, _| b());
        t.list.connect_row_activated(move |_, _| c());
        t.buttons[0].connect_clicked(move |_| d());
        t.buttons[1].connect_clicked(move |_| e());
        // Las flechas e Intro funcionan también mientras se escribe en el buscador.
        let (me, k) = (Rc::downgrade(&t), gtk::EventControllerKey::new());
        k.set_propagation_phase(gtk::PropagationPhase::Capture);
        k.connect_key_pressed(move |_, key, _, mods| {
            let Some(t) = me.upgrade().filter(|_| !mods.contains(gdk::ModifierType::ALT_MASK)) else { return glib::Propagation::Proceed };
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let button = GtkWindowExt::focus(&t.win).is_some_and(|f| f.is::<gtk::Button>());
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter if ctrl => t.run(true),
                _ if ctrl => return glib::Propagation::Proceed,
                gdk::Key::Escape if t.entry.text().is_empty() => t.win.close(),
                gdk::Key::Escape => t.entry.set_text(""),
                gdk::Key::Down => t.step(1),
                gdk::Key::Up => t.step(-1),
                gdk::Key::Return | gdk::Key::KP_Enter if !button => t.run(false),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        t.win.add_controller(k);
        t.load();
        t.win.present();
        t.entry.grab_focus();
        t
    }
    fn load(self: &Rc<Self>) {
        self.busy.set(true);
        let (me, dir) = (Rc::downgrade(self), self.directory.clone());
        glib::spawn_future_local(async move {
            let all = gio::spawn_blocking(move || find(Path::new(&dir))).await.unwrap_or_default();
            if let Some(t) = me.upgrade() {
                t.busy.set(false);
                t.all.replace(all);
                t.sort()
            }
        });
    }
    fn sort(&self) {
        if self.busy.get() {
            return;
        }
        let recent = self.app.upgrade().map(|a| a.recent_tasks.borrow().clone()).unwrap_or_default();
        let rows: Vec<Task> = {
            let all = self.all.borrow();
            matching(&all, &self.entry.text(), &recent).into_iter().map(|i| all[i].clone()).collect()
        };
        self.list.remove_all();
        for t in &rows {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            b.append(&label(&format!("{}{}", t.name, if t.needs_args { "…" } else { "" }), "", pango::EllipsizeMode::End));
            let detail = label(&t.detail, "meta", pango::EllipsizeMode::End);
            detail.set_hexpand(true);
            b.append(&detail);
            b.append(&label(&t.source, "meta", pango::EllipsizeMode::Start));
            self.list.append(&gtk::ListBoxRow::builder().child(&b).build())
        }
        let text = if self.all.borrow().is_empty() {
            "No hay tareas en esta carpeta\n\nSe buscan en package.json, Makefile, justfile, Taskfile.yml, Cargo.toml, go.mod, Package.swift y composer.json."
        } else {
            "Nada coincide con la búsqueda"
        };
        self.message.set_text(text);
        self.stack.set_visible_child_name(if rows.is_empty() { "vacío" } else { "lista" });
        self.rows.replace(rows);
        self.list.select_row(self.list.row_at_index(0).as_ref());
        if let Some(a) = self.list.adjustment() {
            a.set_value(0.0)
        }
        self.look()
    }
    pub fn current(&self) -> Option<Task> {
        let i = self.list.selected_row()?.index() as usize;
        self.rows.borrow().get(i).cloned()
    }
    /// Enseña el comando de la elegida.
    fn look(&self) {
        let t = self.current();
        self.command.set_text(&t.as_ref().map(|t| t.text()).unwrap_or_default());
        self.buttons.iter().for_each(|b| b.set_sensitive(t.is_some()));
        self.buttons[1].set_label(if t.is_some_and(|t| t.needs_args) { "Escribir" } else { "Ejecutar" })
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
    pub fn run(self: &Rc<Self>, new_tab: bool) {
        // Los comandos llevan rutas desde esa carpeta: si ya no está, no valen.
        let (Some(t), Some(app), true) = (self.current(), self.app.upgrade(), Path::new(&self.directory).is_dir()) else { return WidgetExt::display(&self.win).beep() };
        self.win.close();
        app.launch_task(&t, &self.directory, self.pane.upgrade(), self.origin.upgrade(), new_tab)
    }
}
