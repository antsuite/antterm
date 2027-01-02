//! antTerm para Linux: interfaz GTK4 sobre el motor común.
extern crate gtk4 as gtk;

mod boxes;
mod draw;
mod history;
mod notifier;
mod panel;
mod palette;
mod recorder;
mod smoke;
mod split;
mod tabbar;
mod tasks;
mod ui;
mod view;
mod window;

use antterm_core::history::Entry;
use antterm_core::{git, lang, tabs, Config, SavedTab, VERSION};
use antterm_core::t;
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use history::History;
use notifier::Notifier;
use recorder::Recorder;
use tasks::Tasks;
use view::TerminalView;
use window::{Launch, Window};

pub struct App {
    pub gtk: gtk::Application,
    config: RefCell<Rc<Config>>,
    pub windows: RefCell<Vec<Rc<Window>>>,
    /// Fijadas sin ventana: al arrancar, todas; después, las de ventanas cerradas.
    pub parked: RefCell<Vec<SavedTab>>,
    stored: RefCell<Vec<SavedTab>>,
    checking_updates: Cell<bool>,
    warned: Cell<bool>,
    pub recorder: Rc<Recorder>,
    pub notifier: Notifier,
    pub history: RefCell<Option<Rc<History>>>,
    pub tasks: RefCell<Option<Rc<Tasks>>>,
    /// Las tareas lanzadas desde que se abrió la app, la última delante.
    pub recent_tasks: RefCell<Vec<String>>,
    /// Las que había abiertas al acabar la vez anterior.
    last_session: RefCell<Vec<String>>,
    /// Repositorio y rama de una carpeta. Las pruebas la sustituyen.
    pub find_place: RefCell<FindPlace>,
}
pub type FindPlace = std::sync::Arc<dyn Fn(&str) -> Option<git::head::Place> + Send + Sync>;
impl App {
    pub fn config(&self) -> Rc<Config> {
        self.config.borrow().clone()
    }
    pub fn current(&self) -> Option<Rc<Window>> {
        let w = self.windows.borrow();
        w.iter().find(|w| w.win.is_active()).or_else(|| w.last()).cloned()
    }
    /// Carpeta y tamaño de letra del panel activo, para abrir otro igual.
    fn like_current(&self) -> Launch {
        let v = self.current().and_then(|w| w.current()).map(|t| t.active());
        Launch { directory: v.as_ref().and_then(|v| v.session().working_directory()), font_size: v.map(|v| v.font_size()), ..Default::default() }
    }
    pub fn perform(self: &Rc<Self>, action: &str) {
        let (name, arg) = action.split_once(':').unwrap_or((action, ""));
        match name {
            "new_window" => drop(Window::new(self, self.like_current())),
            "new_tab" => self.tab(self.like_current()),
            "quit" => self.quit(),
            "reopen_tab" => self.reopen(self.recorder.store().map(|s| s.last_group()).unwrap_or_default(), None),
            "reopen_session" => self.reopen(self.remaining(), None),
            "save_workspace" | "open_workspace" => self.workspace(name == "save_workspace"),
            "command_palette" => {
                // Al cerrar el menú se devuelve el foco al terminal antes de abrir el buscador.
                let app = self.clone();
                glib::idle_add_local_once(move || palette::show(&app));
            }
            "show_history" => self.show_history(),
            "show_tasks" => self.show_tasks(),
            "check_updates" => self.check_updates(false),
            "open_config" => self.open_config(),
            "reload_config" => self.reload(Config::load()),
            "tab_position" => self.set_bar("tab-position", arg),
            "tab_groups" => self.set_bar("tab-groups", arg),
            _ => self.current().iter().for_each(|w| w.perform(name, arg)),
        }
    }
    /// Guarda las fijadas si algo cambió.
    pub fn tabs_changed(&self) {
        let mut now = self.parked.borrow().clone();
        for w in self.windows.borrow().iter() {
            now.extend(w.tabs.borrow().iter().filter(|t| t.pinned.get()).map(|t| t.saved()))
        }
        if now == *self.stored.borrow() {
            return;
        }
        let r = tabs::save(&tabs::state_path(), &now);
        self.stored.replace(now);
        if let Err(e) = r {
            if !self.warned.replace(true) {
                self.alert(t!("app.pins_not_saved"), &e)
            }
        }
    }
    // --- Histórico

    pub fn start_history(&self) {
        self.recorder.apply(&self.config(), &self.all_tabs());
        self.last_session.replace(self.recorder.store().map(|s| s.last_session().into_iter().map(|e| e.id).collect()).unwrap_or_default());
        self.warn_history()
    }
    pub fn all_tabs(&self) -> Vec<Rc<window::Tab>> {
        self.windows.borrow().iter().flat_map(|w| w.tabs.borrow().clone()).collect()
    }
    pub fn is_open(&self, id: &str) -> bool {
        self.all_tabs().iter().any(|t| t.record.borrow().id.as_deref() == Some(id))
    }
    pub fn warn_history(&self) {
        // Al arrancar aún no hay ventana sobre la que avisar.
        if let Some(e) = self.current().and_then(|_| self.recorder.error()) {
            self.alert(t!("app.history_not_saved"), &format!("{e}\n{}", t!("app.works_without_history")))
        }
    }
    fn remaining(&self) -> Vec<Entry> {
        let Some(s) = self.recorder.store() else { return vec![] };
        self.last_session.borrow().iter().filter(|id| !self.is_open(id)).filter_map(|id| s.reopenable(id)).collect()
    }
    pub fn offer_session(&self) {
        let n = self.remaining().len();
        if let Some(w) = self.current().filter(|_| n > 0) {
            self.hide_notice();
            w.show_notice(n)
        }
    }
    pub fn hide_notice(&self) {
        self.windows.borrow().iter().for_each(|w| w.hide_notice())
    }
    /// Las abre en esa ventana o en la actual, y deja elegida la última. Lo que falle sigue en el histórico.
    pub fn reopen(&self, entries: Vec<Entry>, to: Option<Rc<Window>>) {
        let Some(w) = to.or_else(|| self.current()) else { return };
        if entries.is_empty() {
            return gtk::prelude::WidgetExt::display(&w.win).beep();
        }
        let failed: Vec<String> = entries.iter().filter_map(|e| {
            let r = w.open_entry(e);
            if r.is_ok() {
                // Una fijada que esperaba ventana ya está aquí.
                self.parked.borrow_mut().retain(|p| p.history.as_ref() != Some(&e.id))
            }
            r.err().map(|e| e.to_string())
        }).collect();
        w.win.present();
        self.tabs_changed();
        self.warn_history();
        if self.remaining().is_empty() {
            self.hide_notice()
        }
        let list = self.history.borrow().clone();
        list.iter().filter(|h| h.win.is_visible()).for_each(|h| h.reload());
        if let Some(e) = failed.last() {
            let title = t!("app.tabs_not_reopened", n = failed.len());
            self.alert(&title, &format!("{e}\n{}", t!("app.still_in_history")))
        }
    }
    fn show_history(self: &Rc<Self>) {
        if self.recorder.store().is_none() {
            return self.alert(t!("app.history_off"), t!("app.history_off_text"));
        }
        let open = self.history.borrow().clone().filter(|h| h.win.is_visible());
        let h = open.unwrap_or_else(|| History::new(self));
        self.history.replace(Some(h.clone()));
        h.show(self.current())
    }

    // --- Tareas del proyecto

    fn show_tasks(self: &Rc<Self>) {
        let Some((w, t)) = self.current().and_then(|w| Some((w.clone(), w.current()?))) else { return };
        let v = t.active();
        let Some(directory) = v.session().working_directory() else { return v.display().beep() };
        if let Some(old) = self.tasks.take() {
            old.win.close()
        }
        self.tasks.replace(Some(Tasks::new(self, &w, &v, directory)));
    }
    /// En el panel si su prompt está vacío y sigue en esa carpeta; si no, en una pestaña nueva.
    pub fn launch_task(self: &Rc<Self>, task: &antterm_core::tasks::Task, directory: &str, pane: Option<TerminalView>, over: Option<Rc<Window>>, new_tab: bool) {
        // Su pestaña pudo pasar a otra ventana, o cerrarse, con la lista abierta.
        let place = pane.and_then(|v| {
            self.windows.borrow().iter().find_map(|w| Some((w.clone(), w.tabs.borrow().iter().find(|t| t.panes().contains(&v))?.clone(), v.clone())))
        });
        let mut done = false;
        if let Some((w, t, v)) = place.as_ref().filter(|_| !new_tab) {
            if v.session().working_directory().as_deref() == Some(directory) && v.launch(task) {
                w.win.present();
                w.select(t);
                t.focus(v);
                done = true
            }
        }
        if !done {
            let open = |w: &Rc<Window>| self.windows.borrow().iter().any(|x| Rc::ptr_eq(x, w));
            let Some(w) = place.as_ref().map(|p| p.0.clone()).or(over.filter(open)).or_else(|| self.current()) else { return };
            let like = place.map(|p| p.1).or_else(|| w.current());
            let l = Launch { directory: Some(directory.into()), font_size: like.as_ref().map(|t| t.active().font_size()), ..Default::default() };
            w.win.present();
            if w.add_tab(l, like.as_ref()).is_none() {
                return;
            }
            if let Some(t) = w.current() {
                t.active().session().run_when_ready(task.text(), !task.needs_args, directory)
            }
        }
        let mut recent = self.recent_tasks.borrow_mut();
        recent.retain(|r| *r != task.id);
        recent.insert(0, task.id.clone());
        recent.truncate(50)
    }

    fn alert(&self, title: &str, text: &str) {
        ui::alert(self.current().map(|w| w.win.clone().upcast()).as_ref(), title, text)
    }
    /// Cambia la barra al momento y lo guarda en la configuración, sin tocar el resto.
    fn set_bar(&self, key: &str, value: &str) {
        let mut c = (*self.config()).clone();
        match (key, value) {
            ("tab-position", "top" | "left" | "right") => c.tab_position = value.into(),
            ("tab-groups", "manual" | "repository") => c.tab_groups = value.into(),
            _ => return,
        }
        let c = Rc::new(c);
        self.config.replace(c.clone());
        self.show_bar();
        self.windows.borrow().iter().for_each(|w| w.place_bar(&c));
        if let Err(e) = Config::save_value(&Config::default_path(), key, value, template()) {
            self.alert(t!("app.config_not_saved"), &format!("{e}\n{}", t!("app.this_session_only")))
        }
    }
    /// Marca en el menú la posición y el modo de agrupar.
    fn show_bar(&self) {
        let c = self.config();
        for (name, value) in [("tab-position", &c.tab_position), ("tab-groups", &c.tab_groups)] {
            if let Some(a) = self.gtk.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                a.set_state(&value.to_variant())
            }
        }
    }
    fn tab(self: &Rc<Self>, l: Launch) {
        match self.current() {
            Some(w) => drop(w.add_tab(l, w.current().as_ref())),
            None => drop(Window::new(self, l)),
        }
    }
    fn quit(self: &Rc<Self>) {
        let busy = self.windows.borrow().iter().flat_map(|w| w.busy()).collect();
        let me = self.clone();
        if let Some(w) = self.current() {
            w.confirm(busy, move || {
                // Todas a la vez: vuelven juntas.
                me.recorder.close(&me.all_tabs(), true);
                let all = me.windows.borrow().clone();
                all.iter().for_each(|w| w.force_close())
            })
        }
    }
    pub fn reload(&self, c: Config) {
        let c = Rc::new(c);
        let old = self.config.replace(c.clone());
        self.show_bar();
        ui::style(&c);
        self.windows.borrow().iter().for_each(|w| w.apply(&c));
        if (c.tab_history, c.tab_history_days, c.tab_history_size) != (old.tab_history, old.tab_history_days, old.tab_history_size) {
            self.recorder.apply(&c, &self.all_tabs());
            self.tabs_changed();
            self.warn_history()
        }
        self.notifier.apply(self, &c);
        self.show_errors()
    }
    /// Lo que no se pudo aplicar de la configuración.
    pub fn problems(&self) -> Vec<String> {
        let c = self.config();
        let mut e = c.errors.clone();
        if self.current().is_some_and(|w| draw::resolve(&w.win.create_pango_context(), &c.font_family).is_none()) {
            e.push(t!("app.font_missing", name = c.font_family))
        }
        e
    }
    fn show_errors(&self) {
        let e = self.problems();
        if !e.is_empty() {
            self.alert(t!("app.config_errors"), &(e.into_iter().take(12).collect::<Vec<_>>().join("\n") + "\n\n" + t!("app.config_rest_applied")))
        }
    }
    fn check_updates(self: &Rc<Self>, automatic: bool) {
        if automatic && !self.config().update_check { return }
        if self.checking_updates.replace(true) { return }
        let app = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || antterm_core::updates::check(automatic)).await.ok().flatten();
            app.checking_updates.set(false);
            if automatic && (!app.config().update_check || result.as_deref().is_none_or(str::is_empty)) { return }
            let Some(w) = app.current() else { return };
            let Some(version) = result else { return app.alert("antTerm", t!("updates.error")) };
            if version.is_empty() { return app.alert("antTerm", t!("updates.latest")) }
            let url = format!("https://github.com/antsuite/antterm/releases/tag/v{version}");
            let title = t!("updates.new", version = version);
            let parent = w.win.clone();
            let exe = std::env::current_exe().unwrap_or_default();
            let detail = if exe.starts_with("/nix/store") {
                t!("updates.nix")
            } else if exe == std::path::Path::new("/usr/bin/antterm") && std::path::Path::new("/var/lib/dpkg/info/antterm.list").exists() {
                t!("updates.deb")
            } else { t!("updates.linux") };
            ui::confirm(&w.win, &title, detail, t!("updates.view"), move || {
                gtk::UriLauncher::new(&url).launch(Some(&parent), gio::Cancellable::NONE, |_| {})
            });
        });
    }
    fn open_config(self: &Rc<Self>) {
        let path = Config::default_path();
        if !path.exists() {
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, template()));
            if let Err(e) = made {
                return ui::alert(self.current().map(|w| w.win.clone().upcast()).as_ref(), t!("app.config_not_created"), &e.to_string());
            }
        }
        // Se edita aquí mismo: no todos los escritorios tienen un editor gráfico asociado.
        let editor = ["VISUAL", "EDITOR"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()));
        let editor = editor.unwrap_or_else(|| ["nano", "nvim", "vim"].into_iter().find(|e| git::find(e).is_some()).unwrap_or("vi").into());
        let command = vec!["/bin/sh".into(), "-c".into(), format!("exec {editor} \"$1\""), "sh".into(), path.to_string_lossy().into()];
        self.tab(Launch { command: Some(command), ..self.like_current() })
    }
}

/// Lo que se escribe al crear la configuración, en el idioma de la app.
fn template() -> &'static str {
    match lang::current() {
        lang::Lang::Es => include_str!("../data/config.es.example"),
        lang::Lang::En => include_str!("../data/config.example"),
    }
}
fn parse(args: &[String], cwd: Option<String>) -> Result<Launch, String> {
    // Los lanzadores de escritorio arrancan en «/»: en ese caso se usa la carpeta configurada.
    let mut l = Launch { directory: cwd.filter(|d| d != "/"), ..Default::default() };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-e" | "--" => {
                let rest: Vec<String> = it.by_ref().cloned().collect();
                if rest.is_empty() {
                    return Err(t!("cli.needs_command", option = a));
                }
                l.command = Some(rest)
            }
            "-d" | "--working-directory" => l.directory = Some(it.next().ok_or(t!("cli.needs_folder", option = a))?.clone()),
            _ => match a.strip_prefix("--working-directory=") {
                Some(d) => l.directory = Some(d.into()),
                None => return Err(t!("cli.unknown_option", option = a)),
            },
        }
    }
    Ok(l)
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    // La prueba interna compara textos en español.
    if args.iter().any(|a| a == "--smoke-test") && std::env::var_os("ANTTERM_LANGUAGE").is_none_or(|v| v.is_empty()) {
        std::env::set_var("ANTTERM_LANGUAGE", "es")
    }
    lang::start(&lang::from_environment(|k| std::env::var(k).ok()));
    match args.get(1).map(|s| s.as_str()) {
        Some("--version") => {
            println!("antTerm {VERSION}");
            return glib::ExitCode::SUCCESS;
        }
        Some("-h" | "--help") => {
            println!("{}", t!("cli.help_linux"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {}
    }
    let smoke = args.iter().position(|a| a == "--smoke-test").map(|i| args.get(i + 1).cloned().unwrap_or_else(|| "/tmp/antterm-smoke".into()));
    if let (None, Err(e)) = (&smoke, parse(&args[1..], None)) {
        eprintln!("antterm: {e}\n\n{}", t!("cli.help_linux"));
        return glib::ExitCode::from(2);
    }
    if smoke.is_some() {
        smoke::prepare()
    }
    git::set_trash(|p| gio::File::for_path(p).trash(gio::Cancellable::NONE).map_err(|e| e.message().to_string()));
    glib::set_application_name("antTerm");

    let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    if smoke.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE
    }
    let gtk = gtk::Application::new(Some("dev.antterm.app"), flags);
    let app = Rc::new(App { gtk: gtk.clone(), config: RefCell::default(), windows: RefCell::default(), parked: RefCell::default(), stored: RefCell::default(), checking_updates: Cell::default(), warned: Cell::default(), recorder: Rc::new(Recorder::new()), notifier: Notifier::default(), history: RefCell::default(), tasks: RefCell::default(), recent_tasks: RefCell::default(), last_session: RefCell::default(), find_place: RefCell::new(std::sync::Arc::new(|d| git::head::place(d.as_ref()))) });

    let (a, testing) = (app.clone(), smoke.is_some());
    gtk.connect_startup(move |g| {
        // La prueba interna empieza en la vista clásica; las tarjetas tienen su parte.
        a.config.replace(Rc::new(if testing { Config { command_cards: false, ..Config::default() } } else { Config::load() }));
        let me = Rc::downgrade(&a);
        ui::watch_appearance(g, move || {
            if let Some(a) = me.upgrade() {
                ui::style(&a.config());
                let all = a.windows.borrow().clone();
                all.iter().flat_map(|w| w.tabs.borrow().clone()).flat_map(|t| t.panes()).for_each(|v| v.appearance_changed())
            }
        });
        ui::style(&a.config());
        let run = gio::SimpleAction::new("do", Some(glib::VariantTy::STRING));
        let me = Rc::downgrade(&a);
        run.connect_activate(move |_, v| {
            if let (Some(a), Some(s)) = (me.upgrade(), v.and_then(|v| v.str())) {
                a.perform(s)
            }
        });
        g.add_action(&run);
        for (name, action, value) in [("tab-position", "tab_position", a.config().tab_position.clone()), ("tab-groups", "tab_groups", a.config().tab_groups.clone())] {
            let x = gio::SimpleAction::new_stateful(name, Some(glib::VariantTy::STRING), &value.to_variant());
            let me = Rc::downgrade(&a);
            x.connect_activate(move |_, v| {
                if let (Some(a), Some(s)) = (me.upgrade(), v.and_then(|v| v.str())) {
                    a.perform(&format!("{action}:{s}"))
                }
            });
            g.add_action(&x)
        }
        let show = gio::SimpleAction::new("show-pane", Some(glib::VariantTy::STRING));
        let me = Rc::downgrade(&a);
        show.connect_activate(move |_, v| {
            if let (Some(a), Some(s)) = (me.upgrade(), v.and_then(|v| v.str())) {
                a.notifier.open(&a, s)
            }
        });
        g.add_action(&show);
        if !testing {
            a.start_history()
        }
        // Un cambio de rama hecho en otro programa.
        let me = Rc::downgrade(&a);
        glib::timeout_add_seconds_local(3, move || {
            let Some(a) = me.upgrade() else { return glib::ControlFlow::Break };
            if a.windows.borrow().iter().any(|w| w.win.is_active()) {
                a.all_tabs().iter().for_each(|t| t.refresh_place())
            }
            glib::ControlFlow::Continue
        });
        let saved = tabs::load(&tabs::state_path());
        a.stored.replace(saved.clone());
        a.parked.replace(saved);
        if !testing {
            let weak = Rc::downgrade(&a);
            glib::timeout_add_seconds_local(3600, move || {
                let Some(app) = weak.upgrade() else { return glib::ControlFlow::Break };
                app.check_updates(true);
                glib::ControlFlow::Continue
            });
        }
        let about = gio::SimpleAction::new("about", None);
        let me = Rc::downgrade(&a);
        about.connect_activate(move |_, _| {
            let d = gtk::AboutDialog::builder().program_name("antTerm").version(VERSION).logo_icon_name("dev.antterm.app").comments(t!("app.about")).modal(true).build();
            d.set_transient_for(me.upgrade().and_then(|a| a.current()).map(|w| w.win.clone()).as_ref());
            d.present()
        });
        g.add_action(&about);
    });
    let a = app.clone();
    gtk.connect_command_line(move |_, c| {
        let first = a.windows.borrow().is_empty();
        let l = if smoke.is_some() {
            Ok(Launch { directory: Some("/tmp".into()), ..Default::default() })
        } else {
            let args: Vec<String> = c.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
            parse(&args, c.cwd().map(|p| p.to_string_lossy().into_owned()))
        };
        match l {
            Err(_) => return glib::ExitCode::from(2), // ya se comprobó al arrancar
            Ok(l) => drop(Window::new(&a, l)),
        }
        if first {
            if smoke.is_none() { a.check_updates(true) }
            a.offer_session();
            a.warn_history();
            a.show_errors()
        }
        if let Some(d) = &smoke {
            smoke::start(a.clone(), d.clone())
        }
        glib::ExitCode::SUCCESS
    });
    gtk.run()
}

impl App {
    fn workspace(self: &Rc<Self>, save: bool) {
        use antterm_core::history::workspace;
        let Some(parent) = self.current() else { return };
        let dialog = gtk::FileDialog::new();
        let app = self.clone();
        let done = move |result: Result<gio::File, glib::Error>| {
            let path = match result {
                Ok(file) => file.path(),
                Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
                Err(e) => return app.alert(t!("workspace.error"), &e.to_string()),
            };
            let Some(path) = path else { return app.alert(t!("workspace.error"), t!("workspace.invalid")) };
            let result = if save {
                let windows: Vec<_> = app.windows.borrow().iter().map(|w| w.snapshot()).collect();
                workspace::save(&path, &windows)
            } else {
                workspace::load(&path).map(|windows| {
                    for window in windows {
                        if Window::create(&app, Launch::default(), Some(window)).is_none() { break }
                    }
                    app.tabs_changed()
                })
            };
            if let Err(e) = result { app.alert(t!("workspace.error"), &e) }
        };
        if save {
            dialog.set_title(t!("workspace.save"));
            dialog.set_initial_name(Some("Workspace.antterm"));
            dialog.save(Some(&parent.win), gio::Cancellable::NONE, done);
        } else {
            dialog.set_title(t!("workspace.open"));
            dialog.open(Some(&parent.win), gio::Cancellable::NONE, done);
        }
    }
}
