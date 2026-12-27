//! Rutas de archivo: se subrayan con Ctrl si existen, se abren en el editor y se recorren las de un comando que falló.
//! El disco se mira siempre en otro hilo: puede tardar o no responder nunca.
use super::*;
use antterm_core::places::errors;
use antterm_core::t;
use std::path::{Path, PathBuf};

type Look = Box<dyn FnOnce(&TerminalView)>;
#[derive(Clone)]
struct Chosen {
    card: u32,
    place: FilePlace,
    file: PathBuf,
    text: String,
}
fn text(t: &Terminal, p: &FilePlace) -> String {
    t.text_in(&Selection::new(p.span.start, p.span.end))
}
#[derive(Default)]
pub struct Files {
    /// Lo que parece una ruta bajo el puntero, con Ctrl; si ya se sabe si existe, y el archivo.
    place: RefCell<Option<FilePlace>>,
    known: Cell<bool>,
    file: RefCell<Option<PathBuf>>,
    /// Una consulta a la vez: si el disco no responde, solo espera la última.
    looking: Cell<bool>,
    next: RefCell<Option<Look>>,
    /// El error que se recorre con el teclado.
    error: RefCell<Option<Chosen>>,
    /// Buscando los errores; las pulsaciones que llegan se suman.
    stepping: Cell<bool>,
    steps: Cell<isize>,
    /// Cambia al dejar de recorrerlos: una respuesta tardía del disco ya no vale.
    turn: Cell<u32>,
    /// El menú está mirando si existe un archivo.
    menu: Arc<AtomicBool>,
}

impl TerminalView {
    fn files(&self) -> &Files {
        &self.imp().files
    }
    /// Si lo que hay bajo el puntero se puede abrir.
    pub fn on_file(&self) -> bool {
        self.files().file.borrow().is_some()
    }
    pub fn chosen_error(&self) -> Option<(PathBuf, Option<usize>)> {
        self.files().error.borrow().as_ref().map(|e| (e.file.clone(), e.place.line))
    }
    /// Lo que se subraya y el error elegido, como selecciones.
    pub(super) fn file_marks(&self) -> (Option<Selection>, Option<Selection>) {
        let select = |p: &FilePlace| Selection::new(p.span.start, p.span.end);
        let under = self.files().place.borrow().as_ref().filter(|_| self.on_file()).map(select);
        (under, self.files().error.borrow().as_ref().map(|e| select(&e.place)))
    }
    /// Al cambiar el ancho, las filas son otras.
    pub(super) fn forget_files(&self) {
        self.forget_error();
        self.point_at(None)
    }
    pub(super) fn forget_error(&self) {
        let f = self.files();
        f.error.take();
        f.steps.set(0);
        f.turn.set(f.turn.get().wrapping_add(1))
    }
    /// La tarjeta del error elegido puede haberse ido.
    pub(super) fn check_error(&self, t: &Terminal) {
        let gone = self.files().error.borrow().as_ref().is_some_and(|e| t.step_card(Some(e.card), 0).is_none() || text(t, &e.place) != e.text);
        if gone {
            self.forget_error()
        }
    }
    /// Lo que hay bajo el puntero con Ctrl. Se puede llamar con el cerrojo del terminal.
    pub(super) fn point_at(&self, p: Option<FilePlace>) {
        let f = self.files();
        if *f.place.borrow() == p {
            return;
        }
        f.place.replace(p.clone());
        f.known.set(false);
        f.file.replace(None);
        let Some(p) = p else { return };
        let v = self.downgrade();
        glib::idle_add_local_once(move || {
            let Some(v) = v.upgrade().filter(|v| v.files().place.borrow().as_ref() == Some(&p)) else { return };
            v.look(p.clone(), move |v, file| {
                let f = v.files();
                if f.place.borrow().as_ref() != Some(&p) {
                    return;
                }
                f.known.set(true);
                f.file.replace(file);
                v.update_cursor();
                v.queue_draw()
            })
        });
    }
    /// Mira en otro hilo si existe.
    fn look(&self, p: FilePlace, then: impl FnOnce(&TerminalView, Option<PathBuf>) + 'static) {
        let go: Look = Box::new(move |v| {
            v.files().looking.set(true);
            let (dir, v) = (v.session().working_directory(), v.downgrade());
            glib::spawn_future_local(async move {
                let found = gio::spawn_blocking(move || p.resolve(dir.as_deref())).await.unwrap_or(None);
                let Some(v) = v.upgrade() else { return };
                then(&v, found);
                v.files().looking.set(false);
                let next = v.files().next.take();
                if let Some(n) = next {
                    n(&v)
                }
            });
        });
        if self.files().looking.get() {
            self.files().next.replace(Some(go));
        } else {
            go(self)
        }
    }
    /// Ctrl+clic. `false` si allí no hay nada que abrir. `url`: el enlace a un archivo que lo contiene.
    pub(super) fn click_file(&self, p: FilePlace, url: Option<String>) -> bool {
        let f = self.files();
        if f.known.get() && f.place.borrow().as_ref() == Some(&p) {
            let file = f.file.borrow().clone();
            return file.map(|file| self.open_file(file, &p)).is_some();
        }
        // Aún no ha dado tiempo a mirarlo: se abre en cuanto se sepa.
        self.look(p.clone(), move |v, file| match (file, url) {
            (Some(file), _) => v.open_file(file, &p),
            (None, Some(u)) => v.open_url(&u),
            _ => {}
        });
        true
    }
    fn open_file(&self, file: PathBuf, p: &FilePlace) {
        let (setting, line, column) = (self.config().editor.clone(), p.line, p.column);
        let dir = p.directory.clone().or_else(|| self.session().working_directory());
        let v = self.downgrade();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || editor::open(&setting, &file.to_string_lossy(), line, column)).await;
            let (Some(v), Ok(r)) = (v.upgrade(), r) else { return };
            match r {
                Ok(None) => {}
                Ok(Some(command)) => v.emit(ViewEvent::Run(command, dir)),
                Err(e) => ui::alert(v.root().and_downcast::<gtk::Window>().as_ref(), t!("terminal.file_not_opened"), &e),
            }
        });
    }
    /// La tarjeta de los errores que se recorren.
    pub(super) fn error_card(&self) -> Option<u32> {
        let now = self.selected_card().or_else(|| self.files().error.borrow().as_ref().map(|e| e.card));
        self.session().with(|t| t.error_card(now))
    }
    pub(super) fn step_error(&self, delta: isize) {
        let Some(card) = self.error_card() else { return self.display().beep() };
        let f = self.files();
        f.steps.set(f.steps.get() + delta);
        if f.stepping.replace(true) {
            return;
        }
        let (found, texts) = self.session().with(|t| {
            let v = t.card_places(card);
            let texts: Vec<String> = v.iter().map(|p| text(t, p)).collect();
            (v, texts)
        });
        let (cols, dir, turn) = (self.grid().0, self.session().working_directory(), f.turn.get());
        let v = self.downgrade();
        glib::spawn_future_local(async move {
            let all = gio::spawn_blocking(move || {
                let v = errors(&found, dir.as_deref());
                v.into_iter().map(|(i, f)| (found[i].clone(), f, texts[i].clone())).collect::<Vec<_>>()
            });
            let (all, Some(v)) = (all.await.unwrap_or_default(), v.upgrade()) else { return };
            v.files().stepping.set(false);
            let delta = v.files().steps.take();
            if v.files().turn.get() != turn {
                // Se dejó; pero puede haberse vuelto a pedir.
                return if delta != 0 { v.step_error(delta) };
            }
            if delta == 0 || v.grid().0 != cols || v.session().with(|t| t.step_card(Some(card), 0).is_none()) {
                return;
            }
            if all.is_empty() {
                return v.display().beep();
            }
            let (n, now) = (all.len() as isize, v.files().error.borrow().clone().filter(|e| e.card == card));
            let at = now.and_then(|e| all.iter().position(|(p, f, _)| *f == e.file && p.line == e.place.line));
            let next = at.map_or(if delta > 0 { delta - 1 } else { delta }, |a| a as isize + delta).rem_euclid(n);
            let (place, file, was) = all[next as usize].clone();
            // El programa pudo borrar o repintar mientras tanto.
            if v.session().with(|t| text(t, &place)) != was {
                return;
            }
            v.stop_glide();
            v.session().with(|t| {
                t.selection = None;
                t.reveal(place.span.start.line)
            });
            v.files().error.replace(Some(Chosen { card, place, file, text: was }));
            v.queue_draw()
        });
    }
    /// Intro abre el error elegido y Escape lo deja. `true` si la tecla era para eso.
    pub(super) fn error_key(&self, k: Key) -> bool {
        let Some(e) = self.files().error.borrow().clone().filter(|_| matches!(k, Key::Enter | Key::Escape)) else { return false };
        if k == Key::Enter { self.open_file(e.file, &e.place) } else { self.forget_error() }
        self.queue_draw();
        true
    }
    /// Acciones del menú para el archivo bajo un punto. El menú no puede esperar: si el disco tarda, no salen.
    pub(super) fn file_items(&self, p: (f64, f64)) -> bool {
        self.insert_action_group("file", gio::ActionGroup::NONE);
        let found = self.session().with(|t| self.cell_at(t, p).and_then(|c| t.place_at(c)));
        // Con el disco parado no se lanza otra consulta por cada clic.
        let Some(found) = found.filter(|_| !self.files().menu.swap(true, Ordering::AcqRel)) else { return false };
        let (tx, rx) = std::sync::mpsc::channel();
        let (place, dir) = (found.clone(), self.session().working_directory());
        let busy = self.files().menu.clone();
        gio::spawn_blocking(move || {
            let r = place.resolve(dir.as_deref());
            busy.store(false, Ordering::Release);
            tx.send(r)
        });
        let Ok(Some(file)) = rx.recv_timeout(Duration::from_millis(150)) else { return false };
        let group = gio::SimpleActionGroup::new();
        let add = |name: &str, f: Box<dyn Fn(&TerminalView, &Path)>| {
            let a = gio::SimpleAction::new(name, None);
            let file = file.clone();
            a.connect_activate(glib::clone!(#[weak(rename_to = v)] self, move |_, _| f(&v, &file)));
            group.add_action(&a)
        };
        add("open", Box::new(move |v, f| v.open_file(f.into(), &found)));
        add("copy-path", Box::new(|v, f| v.clipboard().set_text(&f.to_string_lossy())));
        add("reveal", Box::new(|v, f| {
            let w = v.root().and_downcast::<gtk::Window>();
            gtk::FileLauncher::new(Some(&gio::File::for_path(f))).open_containing_folder(w.as_ref(), gio::Cancellable::NONE, |_| {})
        }));
        self.insert_action_group("file", Some(&group));
        true
    }
}
