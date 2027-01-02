//! Ventanas, pestañas y acciones.
use crate::panel::GitPanel;
use crate::split::SplitContainer;
use crate::tabbar::TabBar;
use crate::ui;
use crate::view::{TerminalView, ViewEvent};
use crate::App;
use crate::recorder::{self, Record};
use antterm_core::history::{note, workspace, Entry, SavedPane};
use antterm_core::notify::Mark;
use antterm_core::split::{Direction, SplitTree};
use antterm_core::git::head::Place;
use antterm_core::groups::{arrange, drop_at, labels, move_group, worst, Slot, Target};
use antterm_core::tabs::{clean_name, moved};
use antterm_core::{Config, SavedTab, TabColor};
use antterm_core::t;
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

pub struct Tab {
    pub root: gtk::Paned,
    pub splits: SplitContainer,
    pub panel: Rc<GitPanel>,
    panes: RefCell<Vec<TerminalView>>,
    active: RefCell<TerminalView>,
    /// El que recupera el foco al acabar de cambiar de pestaña. Elegir uno lo anula.
    refocus: RefCell<Option<TerminalView>>,
    /// None: título automático.
    pub name: RefCell<Option<String>>,
    pub color: Cell<Option<TabColor>>,
    pub pinned: Cell<bool>,
    /// El grupo que le puso el usuario; se conserva aunque ahora se agrupe por repositorio.
    pub group: RefCell<Option<String>>,
    /// Con el que está colocada en la barra: el suyo o la raíz de su repositorio.
    pub key: RefCell<Option<String>>,
    /// Repositorio y rama del panel activo, y la carpeta de la que se leyeron.
    pub place: RefCell<Option<Place>>,
    place_of: RefCell<Option<String>>,
    lookup: Cell<Lookup>,
    /// Ya se leyó dónde está alguna vez.
    settled: Cell<bool>,
    /// Lo que pasó en ella sin que se mirara.
    pub mark: Cell<Option<Mark>>,
    last_directory: RefCell<Option<String>>,
    /// Lo que lleva el histórico.
    pub record: RefCell<Record>,
    /// La carpeta de una fijada que ahora no existe (un disco sin montar): se conserva mientras el shell no vaya a otra.
    missing: RefCell<Option<String>>,
    /// None: según la configuración; si el usuario usa el atajo, manda su elección.
    panel_choice: Cell<Option<bool>>,
    panel_placed: Cell<bool>,
    window: Weak<Window>,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Lookup {
    #[default]
    Idle,
    Waiting,
    Running,
    Again,
}
/// Un grupo de pestañas tal como lo enseña su cabecera.
pub struct Group {
    pub key: String,
    pub name: String,
    pub detail: String,
    pub count: usize,
    pub folded: bool,
    /// Lo que esconde plegado.
    pub mark: Option<Mark>,
}
pub struct Window {
    pub win: gtk::ApplicationWindow,
    /// Las páginas, en el orden de `tabs`; la barra es aparte.
    book: gtk::Notebook,
    pub bar: Rc<TabBar>,
    /// La barra vertical y las páginas; arriba, solo las páginas.
    pub split: gtk::Paned,
    pub outer: gtk::Box,
    place: RefCell<(String, f64)>,
    menu: gtk::MenuButton,
    pub palette: glib::WeakRef<gtk::SearchEntry>,
    pub tabs: RefCell<Vec<Rc<Tab>>>,
    closing: Cell<bool>,
    pub by_repository: Cell<bool>,
    /// Plegados a mano y por repositorio: los del otro modo esperan a que se vuelva a él.
    folded: RefCell<[HashSet<String>; 2]>,
    /// Aviso al pie: lo que había abierto la última vez.
    pub notice: RefCell<Option<gtk::Box>>,
    app: Weak<App>,
}

/// Lo que se abre en un panel nuevo.
#[derive(Default, Clone)]
pub struct Launch {
    pub directory: Option<String>,
    pub font_size: Option<f64>,
    pub command: Option<Vec<String>>,
    /// Contenido de una sesión anterior y la nota que va debajo.
    pub restore: Option<(String, String)>,
}

impl Tab {
    fn new(window: &Rc<Window>, config: Rc<Config>, l: Launch) -> std::io::Result<Rc<Tab>> {
        let v = TerminalView::new(config.clone(), l)?;
        let tree = SplitTree::Leaf(v.id());
        Ok(Self::with(window, config, vec![v], tree))
    }
    /// Vuelve a abrir una guardada, con un shell nuevo en cada panel. Si alguno falla, no queda ninguno.
    fn reopen(window: &Rc<Window>, app: &App, e: &Entry, active_pane: Option<usize>) -> std::io::Result<Rc<Tab>> {
        let store = if active_pane.is_none() {
            Some(app.recorder.store().ok_or(std::io::ErrorKind::NotFound)?)
        } else { None };
        let mut views: Vec<TerminalView> = Vec::new();
        for (i, p) in e.panes.iter().enumerate() {
            let text = store.as_ref().and_then(|s| s.text(&e.id, i)).filter(|t| !t.is_empty());
            let restore = text.map(|t| (t, note(e.closed.unwrap_or(e.updated))));
            match TerminalView::new(app.config(), Launch { directory: existing(&p.directory), restore, ..Default::default() }) {
                Ok(v) => views.push(v),
                Err(e) => {
                    views.iter().for_each(|v| v.shutdown());
                    return Err(e);
                }
            }
        }
        let tree = recorder::tree(&e.layout, &views);
        let t = Self::with(window, app.config(), views, tree);
        t.name.replace(e.name.clone());
        t.color.set(e.color);
        t.pinned.set(e.pinned);
        t.group.replace(e.tab_group.clone());
        if let Some(i) = active_pane {
            t.active.replace(t.panes()[i].clone());
        }
        let active = t.panes().iter().position(|v| *v == t.active()).and_then(|i| e.panes[i].directory.clone());
        if existing(&active).is_none() {
            t.missing.replace(active);
        }
        if store.is_some() { app.recorder.adopt(&t, e) }
        Ok(t)
    }
    fn with(window: &Rc<Window>, config: Rc<Config>, panes: Vec<TerminalView>, tree: SplitTree) -> Rc<Tab> {
        let first = tree.leaves()[0];
        let v = panes.iter().find(|v| v.id() == first).unwrap().clone();
        let last_directory = RefCell::new(v.directory());
        let splits = SplitContainer::new();
        let panel = GitPanel::new(config.git_pull_requests);
        let root = gtk::Paned::builder().orientation(gtk::Orientation::Horizontal).start_child(&splits).end_child(&panel.root).build();
        root.set_resize_end_child(false);
        root.set_shrink_start_child(false);
        root.set_shrink_end_child(false);
        panel.root.set_visible(false);
        let t = Rc::new(Tab {
            root, splits, panel, panes: RefCell::default(), active: RefCell::new(v.clone()), refocus: RefCell::default(), name: RefCell::default(), color: Cell::default(),
            pinned: Cell::default(), group: RefCell::default(), key: RefCell::default(), place: RefCell::default(), place_of: RefCell::default(), lookup: Cell::default(), settled: Cell::default(), mark: Cell::default(), last_directory, record: RefCell::default(), missing: RefCell::default(), panel_choice: Cell::new(None),
            panel_placed: Cell::new(false), window: Rc::downgrade(window),
        });
        t.splits.set_color(ui::divider(v.background()));
        panes.iter().for_each(|v| t.add(v));
        t.splits.set_tree(tree);
        let w = Rc::downgrade(&t);
        t.panel.set_repository_changed(move || w.upgrade().iter().for_each(|t| t.update_panel()));
        let w = Rc::downgrade(&t);
        t.panel.set_focus_terminal(move || {
            w.upgrade().iter().for_each(|t| {
                t.active().grab_focus();
            })
        });
        t
    }
    pub fn active(&self) -> TerminalView {
        self.active.borrow().clone()
    }
    /// Da el foco a un panel; las acciones siguientes ya se dirigen a él.
    pub fn focus(&self, v: &TerminalView) {
        self.refocus.take();
        self.active.replace(v.clone());
        v.grab_focus();
        self.panes().iter().for_each(|p| p.queue_draw());
        self.follow()
    }
    pub fn panes(&self) -> Vec<TerminalView> {
        self.panes.borrow().clone()
    }
    fn pane(&self, id: u64) -> Option<TerminalView> {
        self.panes.borrow().iter().find(|p| p.id() == id).cloned()
    }
    pub fn is_shown(&self) -> bool {
        self.panel.root.is_visible()
    }
    fn add(self: &Rc<Self>, v: &TerminalView) {
        let o = gtk::Overlay::builder().child(v).build();
        v.set_overlay(&o);
        self.panes.borrow_mut().push(v.clone());
        self.splits.add(v.id(), &o);
        let t = Rc::downgrade(self);
        v.set_hook(move |v, e| {
            let Some(t) = t.upgrade() else { return };
            match e {
                ViewEvent::Action(a) => {
                    t.active.replace(v.clone());
                    if let Some(app) = t.window.upgrade().and_then(|w| w.app.upgrade()) {
                        app.perform(&a)
                    }
                }
                ViewEvent::Focused => {
                    t.active.replace(v.clone());
                    t.panes().iter().for_each(|p| p.queue_draw());
                    t.follow();
                    t.refresh_place()
                }
                ViewEvent::Changed => {
                    if *t.active.borrow() == *v {
                        t.follow();
                        t.refresh_place()
                    } else { drop(v.directory()) }
                    if let Some(a) = t.app() {
                        a.recorder.changed(&t);
                        a.warn_history();
                        if v.session().used() {
                            a.hide_notice()
                        }
                    }
                }
                ViewEvent::Cleared => t.app().iter().for_each(|a| a.recorder.flush(&t)),
                ViewEvent::Run(command, directory) => {
                    t.active.replace(v.clone());
                    t.split_with(Direction::Right, Launch { directory, command: Some(command), ..Default::default() })
                }
                ViewEvent::Notice(e) => t.app().iter().for_each(|a| a.notifier.handle(a, &t, v, e.clone())),
                ViewEvent::Exited => {
                    // Si el shell falló al abrir, la fijada queda para la próxima vez.
                    let keep = gtk::subclass::prelude::ObjectSubclassIsExt::imp(v).failed_to_start.get();
                    if let Some(a) = t.window.upgrade().and_then(|w| w.app.upgrade()).filter(|_| keep && t.pinned.get() && t.panes.borrow().len() == 1) {
                        a.parked.borrow_mut().push(t.saved());
                        t.pinned.set(false)
                    }
                    t.close(v)
                }
            }
        });
        self.update_siblings()
    }
    pub fn window(&self) -> Option<Rc<Window>> {
        self.window.upgrade()
    }
    pub fn set_mark(&self, m: Option<Mark>) {
        self.mark.set(m);
        if let Some(w) = self.window() {
            w.bar.update_marks()
        }
    }
    /// Elige un panel aunque otro esté ampliado.
    pub fn reveal(&self, v: &TerminalView) {
        if self.splits.zoomed().is_some_and(|z| z != v.id()) {
            self.splits.set_zoomed(None)
        }
        self.focus(v)
    }
    pub fn app(&self) -> Option<Rc<App>> {
        self.window.upgrade()?.app.upgrade()
    }
    /// Acaba de entrar en el histórico.
    pub fn recorded(&self) {
        if let Some(a) = self.app().filter(|_| self.pinned.get()) {
            a.tabs_changed()
        }
    }
    fn update_siblings(&self) {
        let p = self.panes();
        p.iter().for_each(|v| v.set_siblings(p.len() > 1))
    }
    pub fn title(&self) -> String {
        self.name.borrow().clone().unwrap_or_else(|| self.automatic_title())
    }
    /// Con nombre, color o fijada: la barra dice algo de ella.
    pub fn is_marked(&self) -> bool {
        self.pinned.get() || self.key.borrow().is_some() && self.key == self.group || self.color.get().is_some() || self.name.borrow().is_some()
    }
    /// Lo que hace falta para volver a abrirla otro día.
    pub fn saved(&self) -> SavedTab {
        if let Some(d) = self.active().session().working_directory() {
            if self.missing.borrow().is_some() && moved(&d, self.active().config().working_directory.as_deref()) {
                self.missing.take();
            }
            self.last_directory.replace(Some(d));
        }
        let directory = self.missing.borrow().clone().or_else(|| self.last_directory.borrow().clone());
        let group = self.group.borrow().clone();
        let folded = group.as_ref().zip(self.window()).is_some_and(|(g, w)| w.folded.borrow()[0].contains(g));
        SavedTab { name: self.name.borrow().clone(), color: self.color.get(), directory, history: self.record.borrow().id.clone(), group, folded }
    }
    /// La segunda línea: la rama o, sin ella, la carpeta.
    pub fn detail(&self) -> (String, bool) {
        if let Some(b) = self.place.borrow().as_ref().and_then(|p| p.branch.clone()) {
            return (b, true);
        }
        let d = self.missing.borrow().clone().or_else(|| self.place_of.borrow().clone()).or_else(|| self.last_directory.borrow().clone());
        (tilde(&d.unwrap_or_default()), false)
    }
    /// Lee la rama en segundo plano. Una lectura a la vez: si el disco no responde, queda lo último que se supo.
    pub fn refresh_place(self: &Rc<Self>) {
        if self.lookup.get() != Lookup::Idle {
            if self.lookup.get() == Lookup::Running {
                self.lookup.set(Lookup::Again)
            }
            return;
        }
        self.lookup.set(Lookup::Waiting);
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            glib::timeout_future(std::time::Duration::from_millis(200)).await;
            let Some((v, dir, find)) = me.upgrade().and_then(|t| {
                t.lookup.set(Lookup::Running);
                let (v, find) = (t.active(), t.app()?.find_place.borrow().clone());
                let dir = v.session().working_directory();
                Some((v, dir, find))
            }) else { return };
            let of = dir.clone();
            let found = gio::spawn_blocking(move || of.and_then(|d| find(&d))).await.unwrap_or(None);
            let Some(t) = me.upgrade() else { return };
            let again = t.lookup.replace(Lookup::Idle) == Lookup::Again;
            // Si mientras tanto se pasó a otro panel, vale la lectura siguiente.
            let same = t.active() == v;
            if same && dir.is_some() && (found != *t.place.borrow() || dir != *t.place_of.borrow()) {
                t.place.replace(found);
                t.place_of.replace(dir);
                t.window().iter().for_each(|w| w.place_changed(&t))
            }
            if again || !same {
                t.refresh_place()
            }
        });
    }
    pub fn automatic_title(&self) -> String {
        self.active().title()
    }
    /// Actualiza título y panel Git según el panel activo.
    fn follow(&self) {
        if let Some(w) = self.window.upgrade() {
            w.titles_changed();
            if let Some(a) = w.app.upgrade().filter(|_| self.pinned.get()) {
                a.tabs_changed() // la carpeta se recuerda
            }
        }
        self.panel.follow(self.active().session().working_directory());
        self.panel.maybe_changed()
    }
    fn update_panel(&self) {
        let width = self.root.width();
        let auto = self.active().config().git_panel == "auto" && self.panel.has_repo() && width >= 700;
        let show = self.panel_choice.get().unwrap_or(auto);
        if show && !self.panel_placed.replace(true) && width > 0 {
            let w = self.active().config().git_panel_width as i32;
            self.root.set_position((width - w - 1).max(240))
        }
        if self.is_shown() == show {
            return;
        }
        let inside = self.root.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(&self.panel.root));
        if !show && inside {
            self.active().grab_focus();
        }
        self.panel.root.set_visible(show);
        self.panel.set_visible(show)
    }
    fn split(self: &Rc<Self>, d: Direction) {
        self.split_with(d, Launch::default())
    }
    /// En la carpeta del panel activo, si no se dice otra.
    fn split_with(self: &Rc<Self>, d: Direction, l: Launch) {
        let v = self.active();
        self.splits.set_zoomed(None);
        let directory = l.directory.or_else(|| v.session().working_directory());
        match TerminalView::new(v.config(), Launch { directory, font_size: Some(v.font_size()), ..l }) {
            Ok(n) => {
                self.add(&n);
                self.splits.edit(|t| t.split(v.id(), n.id(), d));
                self.focus(&n)
            }
            Err(e) => self.failed(&e),
        }
    }
    fn failed(&self, e: &std::io::Error) {
        ui::alert(self.window.upgrade().map(|w| w.win.clone().upcast()).as_ref(), t!("app.no_terminal"), &e.to_string())
    }
    pub fn close(self: &Rc<Self>, v: &TerminalView) {
        if self.panes.borrow().len() <= 1 {
            if let Some(w) = self.window.upgrade() {
                w.remove(self)
            }
            return;
        }
        let order = self.splits.tree().map(|t| t.leaves()).unwrap_or_default();
        let at = order.iter().position(|i| *i == v.id()).unwrap_or(0);
        let was_active = *self.active.borrow() == *v;
        let app = self.app();
        app.iter().for_each(|a| a.recorder.close_pane(v, self));
        self.panes.borrow_mut().retain(|p| p != v);
        if was_active {
            // El foco pasa a un vecino antes de retirar el panel.
            let next = order.iter().rev().skip(order.len() - at).chain(order.iter().skip(at + 1)).find_map(|i| self.pane(*i));
            if let Some(n) = next {
                self.splits.set_zoomed(None);
                self.focus(&n)
            }
        }
        app.iter().for_each(|a| a.notifier.forget(a, v));
        v.shutdown();
        self.splits.remove(v.id());
        self.update_siblings();
        self.follow();
        app.iter().for_each(|a| a.recorder.changed(self))
    }
    fn shutdown(&self) {
        self.record.borrow_mut().stop();
        self.panel.close();
        if let Some(a) = self.app() {
            self.panes().iter().for_each(|v| a.notifier.forget(&a, v))
        }
        self.panes().iter().for_each(|p| p.shutdown())
    }
    fn busy(&self) -> Vec<TerminalView> {
        self.panes().into_iter().filter(is_busy).collect()
    }
}
/// La carpeta, si sigue ahí.
fn existing(d: &Option<String>) -> Option<String> {
    d.clone().filter(|d| std::path::Path::new(d).is_dir())
}
/// Con `~` en lugar de la carpeta personal.
fn tilde(d: &str) -> String {
    match std::env::var("HOME").ok().filter(|h| h.len() > 1).and_then(|h| d.strip_prefix(h.trim_end_matches('/')).map(String::from)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => d.into(),
    }
}
fn is_busy(v: &TerminalView) -> bool {
    !gtk::subclass::prelude::ObjectSubclassIsExt::imp(v).exited.get() && v.session().is_busy()
}

fn running(v: &TerminalView) -> String {
    t!("tabs.still_running", name = v.session().foreground_name().unwrap_or_else(|| t!("tabs.some_process").into()))
}

impl Window {
    pub fn new(app: &Rc<App>, l: Launch) -> Option<Rc<Window>> {
        Self::create(app, l, None)
    }
    pub fn snapshot(&self) -> workspace::Window {
        let tabs = self.tabs.borrow();
        let selected = self.current().and_then(|c| tabs.iter().position(|t| Rc::ptr_eq(t, &c))).unwrap_or(0);
        let tabs = tabs.iter().map(|t| {
            let views = t.panes();
            let active = views.iter().position(|v| *v == t.active()).unwrap_or(0);
            let entry = Entry {
                name: t.name.borrow().clone(), color: t.color.get(), pinned: t.pinned.get(),
                tab_group: t.group.borrow().clone(), layout: recorder::layout(&t.splits.tree().unwrap(), &views),
                panes: views.iter().map(|v| SavedPane { directory: v.directory(), command: None }).collect(),
                id: String::new(), title: String::new(), updated: 0, closed: None, group: String::new(), order: 0, by_app: false,
            };
            workspace::Tab { active, entry }
        }).collect();
        workspace::Window { selected, tabs }
    }
    pub fn create(app: &Rc<App>, l: Launch, saved: Option<workspace::Window>) -> Option<Rc<Window>> {
        let config = app.config();
        let win = gtk::ApplicationWindow::builder().application(&app.gtk).title("antTerm").css_classes(["antterm"]).icon_name("dev.antterm.app").build();
        let book = gtk::Notebook::builder().scrollable(true).show_border(false).show_tabs(false).build();
        let bar = gtk::HeaderBar::new();
        let button = |icon: &'static str, tip: &str, action: &str| {
            let b = gtk::Button::builder().child(&ui::icon(icon)).tooltip_text(tip).focus_on_click(false).build();
            b.update_property(&[gtk::accessible::Property::Label(tip)]);
            b.set_action_target_value(Some(&action.to_variant()));
            b.set_action_name(Some("app.do"));
            b
        };
        bar.pack_start(&button("add", t!("menu.new_tab"), "new_tab"));
        let menu = gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text(t!("menu.main")).focus_on_click(false).build();
        menu.update_property(&[gtk::accessible::Property::Label(t!("menu.main"))]);
        menu.set_menu_model(Some(&ui::main_menu(&config)));
        bar.pack_end(&menu);
        bar.pack_end(&button("panel", t!("menu.git_panel"), "toggle_git_panel"));
        win.set_titlebar(Some(&bar));
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        book.set_hexpand(true);
        book.set_size_request(160, -1);
        split.set_vexpand(true);
        win.set_child(Some(&outer));
        let w = Rc::new_cyclic(|me| Window {
            win, book, bar: TabBar::new(me.clone()), split, outer, place: RefCell::default(), menu, palette: glib::WeakRef::new(), tabs: RefCell::default(), closing: Cell::new(false), by_repository: Cell::new(config.tab_groups == "repository"), folded: RefCell::default(), notice: RefCell::default(), app: Rc::downgrade(app),
        });
        if let Some(saved) = saved {
            let mut opened = Vec::new();
            for tab in saved.tabs {
                match Tab::reopen(&w, app, &tab.entry, Some(tab.active)) {
                    Ok(t) => opened.push(t),
                    Err(e) => {
                        opened.iter().for_each(|t| t.shutdown());
                        w.win.close();
                        app.alert(t!("workspace.error"), &e.to_string());
                        return None;
                    }
                }
            }
            for t in &opened { w.insert(t) }
            w.select(&opened[saved.selected]);
        } else {
            // Las fijadas que esperaban ventana; las que fallen siguen guardadas.
            if app.windows.borrow().is_empty() {
                // Siguen en `parked` mientras tanto: si algo guarda la lista ahora, están todas.
                let waiting = app.parked.borrow().clone();
                let failed: Vec<_> = waiting.into_iter().filter(|s| !w.restore(s)).collect();
                app.parked.replace(failed);
            }
            if w.add_tab(l, None).is_none() && w.tabs.borrow().is_empty() {
                return None;
            }
        }
        let (cw, ch) = w.current()?.active().content_size(config.window_cols, config.window_rows);
        let side = if config.tab_position == "top" { 0 } else { config.tab_bar_width as i32 + 1 };
        w.win.set_default_size(cw + side, ch + 48);
        w.place_bar(&config);
        // Al cerrarse el menú, el foco vuelve al terminal o al nombre que se empezó a editar desde él.
        let me = Rc::downgrade(&w);
        w.menu.connect_active_notify(move |m| {
            if !m.is_active() {
                let me = me.clone();
                glib::idle_add_local_once(move || me.upgrade().iter().for_each(|w| w.focus_back()));
            }
        });
        // El borde de la barra se arrastra, hasta el ancho máximo.
        let me = Rc::downgrade(&w);
        w.split.connect_position_notify(move |p| {
            let Some(w) = me.upgrade().filter(|_| p.width() > 0) else { return };
            let side = w.place.borrow().0.clone();
            match side.as_str() {
                "left" if p.position() > 400 => p.set_position(400),
                "right" if p.position() < p.width() - 401 => p.set_position(p.width() - 401),
                _ => {}
            }
        });

        let me = Rc::downgrade(&w);
        w.win.connect_close_request(move |_| {
            let Some(w) = me.upgrade() else { return glib::Propagation::Proceed };
            let busy = w.busy();
            if !w.closing.get() && !busy.is_empty() {
                let me = Rc::downgrade(&w);
                w.confirm(busy, move || me.upgrade().iter().for_each(|w| w.force_close()));
                return glib::Propagation::Stop;
            }
            w.bar.end_rename(true);
            let tabs = w.tabs.borrow().clone();
            if let Some(a) = w.app.upgrade() {
                // Con la última ventana termina la app.
                a.recorder.close(&tabs, a.windows.borrow().len() == 1);
                // Recuerda las fijadas antes de cerrar sus shells.
                a.parked.borrow_mut().extend(tabs.iter().filter(|t| t.pinned.get()).map(|t| t.saved()));
                a.windows.borrow_mut().retain(|x| !Rc::ptr_eq(x, &w));
                a.tabs_changed()
            }
            tabs.iter().for_each(|t| t.shutdown());
            glib::Propagation::Proceed
        });
        let me = Rc::downgrade(&w);
        w.win.connect_is_active_notify(move |_| {
            for t in me.upgrade().iter().flat_map(|w| w.tabs.borrow().clone()) {
                t.panes().iter().for_each(|p| p.focus_changed());
                t.panel.refresh()
            }
            if let Some((a, t)) = me.upgrade().and_then(|w| Some((w.app.upgrade()?, w.current()?))) {
                a.notifier.seen(&a, &t)
            }
        });
        let me = Rc::downgrade(&w);
        w.book.connect_switch_page(move |_, _, n| {
            // La página cambia al terminar la señal, y GTK enfocaría entonces el primer panel:
            // se recuerda el que estaba en uso.
            let Some(w) = me.upgrade() else { return };
            let Some(t) = w.tab_at(n) else { return };
            t.refocus.borrow_mut().get_or_insert_with(|| t.active());
            glib::idle_add_local_once(move || {
                // Si entretanto se eligió otro panel, por ejemplo al dividir, manda ese.
                let v = t.refocus.take().unwrap_or_else(|| t.active());
                if let Some((a, t)) = w.app.upgrade().zip(w.current()) {
                    a.notifier.seen(&a, &t)
                }
                w.regroup_if_needed();
                w.bar.reload();
                if t.panes().contains(&v) && w.current().is_some_and(|c| Rc::ptr_eq(&c, &t)) && w.bar.entry().is_none() {
                    t.focus(&v);
                    t.update_panel();
                    w.bar.reveal(&t)
                }
            });
        });
        for p in ["default-width", "maximized", "fullscreened"] {
            let me = Rc::downgrade(&w);
            w.win.connect_notify_local(Some(p), move |_, _| {
                let me = me.clone();
                glib::idle_add_local_once(move || me.upgrade().and_then(|w| w.current()).iter().for_each(|t| t.update_panel()));
            });
        }
        app.windows.borrow_mut().push(w.clone());
        w.win.present();
        w.current()?.active().grab_focus();
        Some(w)
    }
    fn focus_back(&self) {
        // GTK puede terminar de cerrar el menú cuando el buscador ya está abierto.
        if let Some(entry) = self.palette.upgrade().filter(|e| e.is_mapped()) {
            entry.grab_focus();
            return;
        }
        match (self.bar.entry(), self.current()) {
            (Some(e), _) => drop(e.grab_focus()),
            (_, Some(t)) => drop(t.active().grab_focus()),
            _ => {}
        }
    }
    fn tab_at(&self, n: u32) -> Option<Rc<Tab>> {
        let page = self.book.nth_page(Some(n))?;
        self.tabs.borrow().iter().find(|t| *t.root.upcast_ref::<gtk::Widget>() == page).cloned()
    }
    pub fn current(&self) -> Option<Rc<Tab>> {
        self.tab_at(self.book.current_page()?)
    }
    /// `like`: la pestaña desde la que se abre. La nueva nace en su grupo.
    pub fn add_tab(self: &Rc<Self>, l: Launch, like: Option<&Rc<Tab>>) -> Option<()> {
        let app = self.app.upgrade()?;
        let t = match Tab::new(self, app.config(), l) {
            Ok(t) => t,
            Err(e) => {
                ui::alert(Some(self.win.upcast_ref()), t!("app.no_terminal"), &e.to_string());
                return None;
            }
        };
        if let Some(o) = like {
            t.group.replace(o.group.borrow().clone());
            // Hasta leer su carpeta, es el mismo sitio.
            t.place.replace(o.place.borrow().clone());
            t.place_of.replace(o.place_of.borrow().clone());
            t.settled.set(o.settled.get());
        }
        self.insert(&t);
        t.active().grab_focus();
        t.follow();
        Some(())
    }
    /// Detrás de la actual; en qué grupo lo dice la propia pestaña.
    fn insert(self: &Rc<Self>, t: &Rc<Tab>) {
        self.bar.end_rename(true);
        t.key.replace(self.wanted_key(t));
        self.tabs.borrow_mut().push(t.clone());
        let last = self.tabs.borrow().len() - 1;
        // En otro grupo, al final: así no lo adelanta a los demás.
        let same = self.current().is_some_and(|c| c.key == t.key);
        let to = self.book.current_page().filter(|_| same).map_or(last, |n| n as usize + 1);
        self.book.append_page(&t.root, gtk::Widget::NONE);
        let order = drop_at(&self.slots(), last, to, t.key.borrow().as_deref());
        self.reorder(order);
        self.select(t);
        self.bar.reload()
    }
    /// Abre una fijada guardada; si su carpeta ya no existe, en la personal.
    pub fn restore(self: &Rc<Self>, s: &SavedTab) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        if let Some(g) = s.group.clone().filter(|_| s.folded) {
            self.folded.borrow_mut()[0].insert(g);
        }
        if let Some(e) = s.history.as_ref().and_then(|id| app.recorder.store()?.reopenable(id)).filter(|e| !app.is_open(&e.id)) {
            if self.open_entry(&Entry { name: s.name.clone(), color: s.color, pinned: true, tab_group: s.group.clone(), ..e }).is_ok() {
                return true;
            }
        }
        let directory = existing(&s.directory);
        let found = directory.is_some();
        match Tab::new(self, app.config(), Launch { directory, ..Default::default() }) {
            Ok(t) => {
                t.name.replace(s.name.clone());
                t.color.set(s.color);
                t.pinned.set(true);
                t.group.replace(s.group.clone());
                if !found {
                    t.missing.replace(s.directory.clone());
                }
                self.insert(&t);
                true
            }
            Err(e) => {
                ui::alert(None, t!("app.pin_not_opened"), &format!("{e}\n{}", t!("app.pin_kept")));
                false
            }
        }
    }
    /// Vuelve a abrir una del histórico.
    pub fn open_entry(self: &Rc<Self>, e: &Entry) -> std::io::Result<()> {
        let app = self.app.upgrade().ok_or(std::io::ErrorKind::NotFound)?;
        let t = Tab::reopen(self, &app, e, None)?;
        self.insert(&t);
        t.active().grab_focus();
        t.follow();
        Ok(())
    }
    pub fn show_notice(&self, n: usize) {
        self.hide_notice();
        let b = gtk::Box::builder().css_classes(["ant-notice"]).build();
        let text = t!("tabs.reopen_last", n = n);
        let open = gtk::Button::builder().label(text).action_name("app.do").action_target(&"reopen_session".to_variant()).build();
        let close = gtk::Button::builder().child(&ui::icon("close")).css_classes(["flat"]).tooltip_text(t!("common.dismiss")).hexpand(true).halign(gtk::Align::End).build();
        close.update_property(&[gtk::accessible::Property::Label(t!("common.dismiss"))]);
        let app = self.app.clone();
        close.connect_clicked(move |_| app.upgrade().iter().for_each(|a| a.hide_notice()));
        b.append(&open);
        b.append(&close);
        self.outer.append(&b);
        self.notice.replace(Some(b));
    }
    pub fn hide_notice(&self) {
        let Some(b) = self.notice.take() else { return };
        let focused = GtkWindowExt::focus(&self.win).is_some_and(|f| f.is_ancestor(&b));
        self.outer.remove(&b);
        if focused {
            self.focus_back()
        }
    }
    pub fn select(&self, t: &Rc<Tab>) {
        self.book.set_current_page(self.book.page_num(&t.root))
    }
    pub fn set_pinned(&self, t: &Rc<Tab>, on: bool) {
        t.pinned.set(on);
        self.regroup();
        self.changed()
    }
    pub fn set_color(&self, t: &Rc<Tab>, c: Option<TabColor>) {
        t.color.set(c);
        self.changed()
    }
    // --- Grupos

    pub fn slots(&self) -> Vec<Slot> {
        self.tabs.borrow().iter().map(|t| Slot { pinned: t.pinned.get(), group: t.key.borrow().clone() }).collect()
    }
    fn wanted_key(&self, t: &Tab) -> Option<String> {
        if self.by_repository.get() { t.place.borrow().as_ref().map(|p| p.root.clone()) } else { t.group.borrow().clone() }
    }
    fn reorder(&self, order: Vec<usize>) {
        if order.iter().copied().eq(0..order.len()) {
            return;
        }
        let old = self.tabs.borrow().clone();
        let new: Vec<_> = order.iter().map(|i| old[*i].clone()).collect();
        self.tabs.replace(new.clone());
        new.iter().enumerate().for_each(|(i, t)| self.book.reorder_child(&t.root, Some(i as u32)))
    }
    /// Coloca cada pestaña en su grupo.
    fn regroup(&self) {
        self.tabs.borrow().iter().for_each(|t| drop(t.key.replace(self.wanted_key(t))));
        self.reorder(arrange(&self.slots()));
        self.forget_folded()
    }
    fn forget_folded(&self) {
        let keys: HashSet<String> = self.tabs.borrow().iter().filter_map(|t| t.key.borrow().clone()).collect();
        self.folded.borrow_mut()[self.by_repository.get() as usize].retain(|k| keys.contains(k))
    }
    fn is_folded(&self, key: &str) -> bool {
        self.folded.borrow()[self.by_repository.get() as usize].contains(key)
    }
    /// Escondida en un grupo plegado. La elegida siempre se ve.
    pub fn is_tucked(&self, t: &Rc<Tab>) -> bool {
        t.key.borrow().as_ref().is_some_and(|k| self.is_folded(k)) && !self.bar.is_held(t) && !self.current().is_some_and(|c| Rc::ptr_eq(&c, t))
    }
    /// En su orden.
    pub fn groups(&self) -> Vec<Group> {
        let tabs = self.tabs.borrow();
        let mut keys: Vec<String> = Vec::new();
        for k in tabs.iter().filter_map(|t| t.key.borrow().clone()) {
            if keys.last() != Some(&k) {
                keys.push(k)
            }
        }
        let names = if self.by_repository.get() { labels(&keys) } else { keys.clone() };
        let make = |(key, name): (String, String)| {
            let own: Vec<_> = tabs.iter().filter(|t| t.key.borrow().as_ref() == Some(&key)).collect();
            let folded = self.is_folded(&key);
            let hidden: Vec<Mark> = own.iter().filter(|t| self.is_tucked(t)).filter_map(|t| t.mark.get()).collect();
            Group { detail: if self.by_repository.get() { tilde(&key) } else { name.clone() }, count: own.len(), folded, mark: worst(&hidden).filter(|_| folded), key, name }
        };
        keys.into_iter().zip(names).map(make).collect()
    }
    pub fn toggle_fold(&self, key: &str) {
        if !self.tabs.borrow().iter().any(|t| t.key.borrow().as_deref() == Some(key)) {
            return;
        }
        {
            let set = &mut self.folded.borrow_mut()[self.by_repository.get() as usize];
            if !set.remove(key) {
                set.insert(key.into());
            }
        }
        self.bar.reload();
        self.app.upgrade().iter().for_each(|a| a.tabs_changed())
    }
    pub fn set_group(&self, t: &Rc<Tab>, name: Option<&str>) {
        let from = self.tabs.borrow().iter().position(|x| Rc::ptr_eq(x, t));
        let Some(from) = from.filter(|_| !self.by_repository.get() && t.group.borrow().as_deref() != name) else { return };
        let order = drop_at(&self.slots(), from, usize::MAX, name);
        t.group.replace(name.map(Into::into));
        self.reorder(order);
        self.regroup();
        self.changed()
    }
    /// Uno nuevo con esa pestaña, con el nombre listo para escribir.
    pub fn new_group(&self, t: &Rc<Tab>, adding: Option<&Rc<Tab>>) {
        if self.by_repository.get() || !self.tabs.borrow().iter().any(|x| Rc::ptr_eq(x, t)) {
            return;
        }
        let taken: HashSet<String> = self.tabs.borrow().iter().filter_map(|t| t.group.borrow().clone()).collect();
        let name = (1..).map(|n| if n == 1 { t!("tabs.default_group").to_string() } else { t!("tabs.default_group_number", number = n) }).find(|n| !taken.contains(n)).unwrap();
        self.set_group(t, Some(&name));
        adding.iter().for_each(|o| self.set_group(o, Some(&name)));
        self.bar.begin_rename_group(&name)
    }
    /// Con el nombre de otro, se unen.
    pub fn rename_group(&self, old: &str, name: &str) {
        let Some(new) = clean_name(name).filter(|n| !self.by_repository.get() && n != old) else { return self.bar.reload() };
        let joins = self.tabs.borrow().iter().any(|t| t.group.borrow().as_ref() == Some(&new));
        {
            let set = &mut self.folded.borrow_mut()[0];
            if set.remove(old) && !joins {
                set.insert(new.clone());
            }
        }
        for t in self.tabs.borrow().iter().filter(|t| t.group.borrow().as_deref() == Some(old)) {
            t.group.replace(Some(new.clone()));
        }
        self.regroup();
        self.changed()
    }
    pub fn ungroup(&self, key: &str) {
        if self.by_repository.get() {
            return;
        }
        self.tabs.borrow().iter().filter(|t| t.group.borrow().as_deref() == Some(key)).for_each(|t| drop(t.group.take()));
        self.regroup();
        self.changed()
    }
    pub fn move_group(&self, key: &str, to: usize) {
        let order = move_group(&self.slots(), key, to);
        if !order.iter().copied().eq(0..order.len()) {
            self.reorder(order);
            self.changed()
        }
    }
    /// Suelta una pestaña arrastrada. Por repositorio, cada una es del suyo: solo cambia el orden.
    pub fn drop_tab(&self, t: &Rc<Tab>, to: usize, group: Option<&str>) {
        let Some(from) = self.tabs.borrow().iter().position(|x| Rc::ptr_eq(x, t)) else { return };
        let same = t.key.borrow().as_deref() == group;
        if self.by_repository.get() && !same {
            return;
        }
        let order = drop_at(&self.slots(), from, to, group);
        if same && order.iter().copied().eq(0..order.len()) {
            return;
        }
        t.key.replace(group.map(Into::into));
        if !self.by_repository.get() {
            t.group.replace(group.map(Into::into));
        }
        self.reorder(order);
        self.forget_folded();
        self.changed()
    }
    pub fn drop_on(&self, t: &Rc<Tab>, target: &Target) {
        match target {
            Target::Between { to, group, .. } => self.drop_tab(t, *to, group.as_deref()),
            Target::Into(k) => self.set_group(t, Some(k)),
            Target::Onto(n) => {
                let Some(o) = self.tabs.borrow().get(*n).cloned() else { return };
                let Some(g) = o.group.borrow().clone() else { return self.new_group(&o, Some(t)) };
                let to = self.tabs.borrow().iter().filter(|x| !Rc::ptr_eq(x, t)).position(|x| Rc::ptr_eq(x, &o)).unwrap() + 1;
                self.drop_tab(t, to, Some(&g))
            }
        }
    }
    pub fn close_group(self: &Rc<Self>, key: &str) {
        let Some(g) = self.groups().into_iter().find(|g| g.key == key) else { return };
        let own: Vec<_> = self.tabs.borrow().iter().filter(|t| t.key.borrow().as_deref() == Some(key)).cloned().collect();
        let busy = own.iter().flat_map(|t| t.busy()).find(|v| v.config().confirm_close);
        let pinned = own.iter().any(|t| t.pinned.get());
        if !pinned && busy.is_none() {
            return self.remove_all(&own);
        }
        let title = t!("tabs.close_group", name = g.name, n = g.count);
        let text: Vec<String> = pinned.then(|| t!("tabs.pins_will_stop").to_string()).into_iter().chain(busy.as_ref().map(running)).collect();
        let (me, at) = (Rc::downgrade(self), self.current().unwrap_or_else(|| own[0].clone()).active());
        ui::confirm(&at, &title, &text.join("\n"), t!("common.close"), move || me.upgrade().iter().for_each(|w| w.remove_all(&own)))
    }
    /// Cambió la carpeta o la rama de una pestaña.
    fn place_changed(&self, t: &Tab) {
        self.bar.update_marks();
        self.regroup_if_needed();
        t.settled.set(true)
    }
    /// A mitad de un arrastre o de un nombre, espera a que acabe.
    pub fn regroup_if_needed(&self) {
        let moved = |t: &Rc<Tab>| *t.key.borrow() != self.wanted_key(t);
        if !self.by_repository.get() || self.bar.is_dragging() || self.bar.entry().is_some() || !self.tabs.borrow().iter().any(moved) {
            return;
        }
        // La que cambia de sitio va al final de su grupo, sin alterar el orden de los demás. La primera vez que se sabe
        // dónde está, en cambio, conserva su posición: al abrir la ventana llegan en cualquier orden.
        let joining: Vec<_> = self.tabs.borrow().iter().filter(|t| t.settled.get() && moved(t)).cloned().collect();
        for t in joining {
            let (key, from) = (self.wanted_key(&t), self.tabs.borrow().iter().position(|x| Rc::ptr_eq(x, &t)).unwrap());
            self.reorder(drop_at(&self.slots(), from, usize::MAX, key.as_deref()));
            t.key.replace(key);
        }
        self.regroup();
        self.bar.reload();
        // Cuando la barra nueva ya tenga medidas.
        if let Some((t, bar)) = self.current().map(|t| (t, Rc::downgrade(&self.bar))) {
            glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || bar.upgrade().iter().for_each(|b| b.reveal(&t)));
        }
    }

    pub fn rename(&self, t: &Rc<Tab>, name: &str) {
        t.name.replace(clean_name(name));
        self.changed()
    }
    fn changed(&self) {
        self.bar.reload();
        self.titles_changed();
        if let Some(a) = self.app.upgrade() {
            a.tabs_changed();
            self.tabs.borrow().iter().for_each(|t| a.recorder.changed(t))
        }
    }
    fn titles_changed(&self) {
        self.bar.update_titles();
        if let Some(t) = self.current() {
            self.win.set_title(Some(&t.title()))
        }
    }
    /// Coloca la barra según la configuración; el ancho arrastrado se respeta si esta no cambia.
    pub fn place_bar(&self, c: &Config) {
        if self.by_repository.get() != (c.tab_groups == "repository") {
            self.bar.end_rename(true);
            self.by_repository.set(!self.by_repository.get());
            self.regroup();
            self.bar.reload()
        }
        let new = (c.tab_position.clone(), c.tab_bar_width);
        if *self.place.borrow() == new {
            return;
        }
        self.bar.end_rename(true);
        self.place.replace(new);
        if let Some(b) = self.bar.root.parent().and_downcast::<gtk::Box>() {
            b.remove(&self.bar.root)
        }
        self.split.set_start_child(gtk::Widget::NONE);
        self.split.set_end_child(gtk::Widget::NONE);
        if self.split.parent().is_none() {
            self.outer.append(&self.split)
        }
        let (bar, book) = (self.bar.root.upcast_ref::<gtk::Widget>(), self.book.upcast_ref::<gtk::Widget>());
        let (first, second) = match c.tab_position.as_str() {
            "left" => (Some(bar), Some(book)),
            "right" => (Some(book), Some(bar)),
            _ => {
                self.outer.prepend(bar);
                (Some(book), None)
            }
        };
        self.split.set_start_child(first);
        self.split.set_end_child(second);
        let left = c.tab_position == "left";
        self.split.set_resize_start_child(!left);
        self.split.set_resize_end_child(left);
        self.split.set_shrink_start_child(false);
        self.split.set_shrink_end_child(false);
        self.bar.set_vertical(c.tab_position != "top");
        let total = if self.split.width() > 0 { self.split.width() } else { self.win.default_width() };
        match c.tab_position.as_str() {
            "left" => self.split.set_position(c.tab_bar_width as i32),
            "right" => self.split.set_position(total - c.tab_bar_width as i32 - 1),
            _ => {}
        }
        if let Some(t) = self.current() {
            t.active().grab_focus();
        }
    }
    /// Una fijada pregunta siempre; las demás, si algo sigue en marcha.
    pub fn close_tab(self: &Rc<Self>, t: &Rc<Tab>) {
        let (me, tab) = (Rc::downgrade(self), t.clone());
        let go = move || me.upgrade().iter().for_each(|w| w.remove(&tab));
        if !t.pinned.get() {
            return self.confirm(t.busy(), go);
        }
        let busy = t.busy().into_iter().find(|v| v.config().confirm_close).map(|v| format!("\n{}", running(&v))).unwrap_or_default();
        let at = self.current().unwrap_or_else(|| t.clone()).active();
        ui::confirm(&at, &t!("tabs.close_pinned", title = t.title()), &format!("{}{busy}", t!("tabs.pin_will_stop")), t!("common.close"), go)
    }
    /// Cierra sin preguntar. Si estaba fijada, se olvida.
    pub fn remove(self: &Rc<Self>, t: &Rc<Tab>) {
        self.remove_all(std::slice::from_ref(t))
    }
    fn remove_all(self: &Rc<Self>, gone: &[Rc<Tab>]) {
        let is_gone = |t: &Rc<Tab>| gone.iter().any(|g| Rc::ptr_eq(g, t));
        let gone: Vec<_> = self.tabs.borrow().iter().filter(|t| is_gone(t)).cloned().collect();
        if gone.is_empty() {
            return;
        }
        let left: Vec<_> = self.tabs.borrow().iter().filter(|t| !is_gone(t)).cloned().collect();
        let header = self.bar.renaming_group().filter(|g| !left.iter().any(|t| t.key.borrow().as_ref() == Some(g)));
        // Si no, el foco se queda donde estaba: en el nombre que se edita, el panel Git o el buscador.
        let refocus = self.current().is_some_and(|c| is_gone(&c)) || header.is_some() || gone.iter().any(|t| self.bar.is_renaming(t));
        if header.is_some() {
            self.bar.end_rename(false)
        }
        gone.iter().for_each(|t| self.bar.forget(t));
        if let Some(a) = self.app.upgrade() {
            // Si eran las últimas, con ellas termina la app.
            a.recorder.close(&gone, left.is_empty() && a.windows.borrow().len() == 1)
        }
        gone.iter().for_each(|t| t.shutdown());
        self.tabs.replace(left);
        if self.tabs.borrow().is_empty() {
            return self.force_close();
        }
        gone.iter().for_each(|t| self.book.remove_page(self.book.page_num(&t.root)));
        self.forget_folded();
        self.changed();
        if let Some(t) = self.current().filter(|_| refocus && self.bar.entry().is_none()) {
            t.active().grab_focus();
        }
    }
    pub fn force_close(&self) {
        self.closing.set(true);
        self.win.close()
    }
    pub fn busy(&self) -> Vec<TerminalView> {
        self.tabs.borrow().iter().flat_map(|t| t.busy()).collect()
    }
    pub fn confirm(&self, busy: Vec<TerminalView>, go: impl FnOnce() + 'static) {
        let Some(v) = busy.first().filter(|v| v.config().confirm_close) else { return go() };
        let at = self.current().map(|t| t.active()).unwrap_or_else(|| v.clone());
        ui::confirm(&at, t!("tabs.close"), &running(v), t!("common.close"), go)
    }
    pub fn apply(&self, c: &Rc<Config>) {
        self.menu.set_menu_model(Some(&ui::main_menu(c)));
        self.place_bar(c);
        for t in self.tabs.borrow().iter() {
            t.panes().iter().for_each(|p| p.apply(c.clone()));
            t.splits.set_color(ui::divider(t.active().background()));
            t.update_panel()
        }
    }

    pub fn perform(self: &Rc<Self>, name: &str, arg: &str) {
        let Some(t) = self.current() else { return };
        let v = t.active();
        if v.perform(name, arg) {
            return;
        }
        let (n, at) = (self.book.n_pages().max(1), self.book.current_page().unwrap_or(0));
        let select = |i: u32| if i < self.book.n_pages() { self.book.set_current_page(Some(i)) };
        match name {
            "new_split" => t.split(Direction::parse(arg).unwrap_or(if v.width() > v.height() { Direction::Right } else { Direction::Down })),
            "goto_split" => {
                let Some(tree) = t.splits.tree().filter(|_| t.panes.borrow().len() > 1) else { return };
                t.splits.set_zoomed(None);
                let next = match Direction::parse(arg) {
                    Some(d) => tree.neighbor(v.id(), d, t.splits.bounds()),
                    None => {
                        let l = tree.leaves();
                        let i = l.iter().position(|x| *x == v.id()).unwrap_or(0);
                        Some(l[(i + if arg == "previous" { l.len() - 1 } else { 1 }) % l.len()])
                    }
                };
                if let Some(p) = next.and_then(|i| t.pane(i)) {
                    t.focus(&p)
                }
            }
            "resize_split" => {
                if let Some((d, px)) = arg.split_once(',').and_then(|(d, p)| Some((Direction::parse(d)?, p.trim().parse::<f64>().ok()?))) {
                    let b = t.splits.bounds();
                    t.splits.edit(|tree| tree.resize(v.id(), d, px, b))
                }
            }
            "equalize_splits" => t.splits.edit(|tree| tree.equalize()),
            "toggle_split_zoom" => {
                if t.panes.borrow().len() > 1 {
                    t.splits.set_zoomed(if t.splits.zoomed().is_none() { Some(v.id()) } else { None })
                }
            }
            "toggle_git_panel" => {
                t.panel_choice.set(Some(!t.is_shown()));
                t.follow();
                t.update_panel()
            }
            "close_surface" if t.panes.borrow().len() == 1 => self.close_tab(&t),
            "close_surface" => {
                let (tab, view) = (t.clone(), v.clone());
                self.confirm(if is_busy(&v) { vec![v] } else { vec![] }, move || tab.close(&view))
            }
            "close_tab" => self.close_tab(&t),
            "rename_tab" => self.bar.begin_rename(&t),
            "new_tab_group" => self.new_group(&t, None),
            "ungroup_tab" => self.set_group(&t, None),
            "toggle_tab_group" => {
                let key = t.key.borrow().clone();
                key.iter().for_each(|k| self.toggle_fold(k))
            }
            "toggle_tab_pin" => self.set_pinned(&t, !t.pinned.get()),
            "tab_color" if arg == "none" => self.set_color(&t, None),
            "tab_color" => {
                if let Some(c) = TabColor::parse(arg) {
                    self.set_color(&t, Some(c))
                }
            }
            "close_window" => self.win.close(),
            "next_tab" => select((at + 1) % n),
            "previous_tab" => select((at + n - 1) % n),
            "last_tab" => select(n - 1),
            "goto_tab" => select(arg.parse::<u32>().unwrap_or(1).saturating_sub(1)),
            "toggle_fullscreen" => self.win.set_fullscreened(!self.win.is_fullscreen()),
            _ => {}
        }
    }
}
