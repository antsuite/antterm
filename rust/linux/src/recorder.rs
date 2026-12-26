//! Guarda las pestañas en el histórico: un rato después de cada cambio y al cerrarlas. Escribe en su propio hilo.
use crate::view::TerminalView;
use crate::window::Tab;
use antterm_core::history::{history_dir, unix_now, wait_before_save, Entry, Panes, SavedPane, Store};
use antterm_core::split::SplitTree;
use antterm_core::{snapshot, Config};
use gtk::{gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

type Job = Box<dyn FnOnce() + Send>;

/// Lo que cada pestaña sabe de su entrada.
#[derive(Default)]
pub struct Record {
    /// None: aún no se ha guardado.
    pub id: Option<String>,
    /// Panel y número de cambios de lo que ya está en disco, por posición.
    written: Vec<(u64, u64)>,
    last: Option<Entry>,
    pub saved_at: Option<Instant>,
    bytes: usize,
    pub timer: Option<glib::SourceId>,
    /// Ya se guardó como cerrada: no hay más que decir.
    done: bool,
}
impl Record {
    pub fn stop(&mut self) {
        if let Some(t) = self.timer.take() {
            t.remove()
        }
    }
}

pub struct Recorder {
    store: RefCell<Option<Arc<Store>>>,
    on: Cell<bool>,
    config: RefCell<Rc<Config>>,
    /// En orden: lo que se encola antes, se escribe antes.
    jobs: Sender<Job>,
    /// El primer error al escribir.
    error: OnceCell<String>,
    warned: Cell<bool>,
    /// Tiempo entre guardados según lo que ocupa la pestaña. Las pruebas lo acortan.
    pub wait: Cell<fn(usize) -> Duration>,
}
fn worth(t: &Tab) -> bool {
    t.record.borrow().id.is_some() || t.panes().iter().any(|v| v.session().used())
}
impl Recorder {
    pub fn new() -> Self {
        let (jobs, todo) = channel::<Job>();
        std::thread::spawn(move || todo.into_iter().for_each(|j| j()));
        Recorder {
            store: RefCell::default(), on: Cell::default(), config: RefCell::default(), jobs, error: OnceCell::new(), warned: Cell::default(),
            wait: Cell::new(wait_before_save),
        }
    }
    /// None: no hay nada que ver ni donde guardar.
    pub fn store(&self) -> Option<Arc<Store>> {
        self.store.borrow().clone()
    }
    /// Un error que aún no se ha enseñado; solo el primero.
    pub fn error(&self) -> Option<String> {
        self.error.get().filter(|_| !self.warned.replace(self.error.get().is_some())).cloned()
    }
    fn failed(&self, r: Result<(), String>) {
        if let Err(e) = r {
            let _ = self.error.set(e);
        }
    }
    /// Al arrancar y al recargar la configuración. Sin guardar, el histórico que hubiera se sigue pudiendo ver.
    pub fn apply(self: &Rc<Self>, c: &Rc<Config>, tabs: &[Rc<Tab>]) {
        self.config.replace(c.clone());
        self.on.set(c.tab_history);
        if self.store().is_none() && (c.tab_history || history_dir().is_dir()) {
            match Store::open(&history_dir()) {
                Ok(s) => {
                    self.store.replace(Some(Arc::new(s)));
                    // Tras un cuelgue, así se sabe cuándo se cerró lo que había.
                    let me = Rc::downgrade(self);
                    glib::timeout_add_local(Duration::from_secs(300), move || {
                        let Some((me, s)) = me.upgrade().and_then(|m| Some((m.clone(), m.store()?))) else { return glib::ControlFlow::Break };
                        me.later(move || s.touch());
                        glib::ControlFlow::Continue
                    });
                }
                Err(e) => self.failed(Err(e)),
            }
        }
        tabs.iter().for_each(|t| if c.tab_history { self.changed(t) } else { self.forget(t) });
        // Antes, que vuelvan las fijadas y se ofrezcan las de la última vez.
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_secs(5), move || me.upgrade().iter().for_each(|m| m.prune()));
    }
    /// Deja de guardar una pestaña abierta y borra lo que hubiera de ella.
    fn forget(&self, t: &Tab) {
        let mut r = t.record.borrow_mut();
        r.stop();
        let old = std::mem::take(&mut *r);
        if let (Some(id), Some(s)) = (old.id, self.store()) {
            self.failed(self.now(move || s.delete(&id)))
        }
    }
    fn later(&self, f: impl FnOnce() + Send + 'static) {
        let _ = self.jobs.send(Box::new(f));
    }
    /// En el hilo de escritura, detrás de lo pendiente, y espera a que acabe.
    fn now<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = channel();
        self.later(move || drop(tx.send(f())));
        rx.recv().expect("el hilo del histórico terminó")
    }
    fn prune(&self) {
        let Some(s) = self.store() else { return };
        let (days, bytes) = (self.config.borrow().tab_history_days, (self.config.borrow().tab_history_size as u64) << 20);
        self.later(move || s.prune(unix_now(), days, bytes))
    }

    /// Programa el guardado. Uno a la vez: lo que cambie mientras tanto entra en él.
    pub fn changed(self: &Rc<Self>, t: &Rc<Tab>) {
        if !self.on.get() || self.store().is_none() || !worth(t) {
            return;
        }
        let mut r = t.record.borrow_mut();
        if r.timer.is_some() || r.done {
            return;
        }
        let wait = self.wait.get();
        let since = r.saved_at.map_or(Duration::MAX, |s| s.elapsed());
        let (me, tab) = (Rc::downgrade(self), Rc::downgrade(t));
        r.timer = Some(glib::timeout_add_local_once(wait(0).max(wait(r.bytes).saturating_sub(since)), move || {
            if let (Some(me), Some(t)) = (me.upgrade(), tab.upgrade()) {
                t.record.borrow_mut().timer = None;
                me.save(&t, false)
            }
        }))
    }
    /// Tras borrar la pantalla: lo borrado sale del disco ya.
    pub fn flush(self: &Rc<Self>, t: &Rc<Tab>) {
        if t.record.borrow().id.is_some() {
            self.save(t, true)
        }
    }
    fn save(self: &Rc<Self>, t: &Rc<Tab>, clearing: bool) {
        let Some(s) = self.store().filter(|_| self.on.get() && worth(t) && !t.record.borrow().done) else { return };
        let is_new = t.record.borrow().id.is_none();
        let (e, texts) = self.capture(t, &s);
        let old = t.record.borrow().last.clone().map(|o| Entry { updated: e.updated, ..o });
        if texts.iter().all(|t| t.is_none()) && old.as_ref() == Some(&e) {
            return;
        }
        t.record.borrow_mut().last = Some(e.clone());
        let (tx, rx) = channel();
        self.later(move || {
            let r = s.save(&e, &texts);
            if r.is_err() && clearing {
                // Lo borrado no se queda aunque no se pueda escribir lo nuevo.
                let _ = s.delete(&e.id);
            }
            let _ = tx.send(r);
        });
        let (me, tab) = (Rc::downgrade(self), Rc::downgrade(t));
        glib::spawn_future_local(async move {
            let Ok(Ok(Err(e))) = gio::spawn_blocking(move || rx.recv()).await else { return };
            let Some(me) = me.upgrade() else { return };
            me.failed(Err(e));
            // Lo que no llegó al disco no cuenta como guardado: se repite entero.
            if let Some(t) = tab.upgrade() {
                {
                    let mut r = t.record.borrow_mut();
                    r.written.clear();
                    r.last = None
                }
                me.changed(&t);
                t.app().iter().for_each(|a| a.warn_history())
            }
        });
        if is_new {
            t.recorded() // la fijada recuerda su entrada
        }
    }
    /// La pestaña como entrada, y el texto de los paneles que cambiaron desde el último guardado.
    fn capture(&self, t: &Tab, s: &Store) -> (Entry, Vec<Option<String>>) {
        let panes = t.panes();
        let mut r = t.record.borrow_mut();
        let id = r.id.get_or_insert_with(|| s.new_id()).clone();
        let (mut texts, mut now) = (Vec::new(), Vec::new());
        for (i, v) in panes.iter().enumerate() {
            let old = r.written.get(i).filter(|w| w.0 == v.id()).map(|w| w.1);
            // Lo reabierto que no se ha usado sigue como estaba: guardarlo solo añadiría otra nota y otro prompt.
            let (text, changes) = v.session().with(|t| match old {
                Some(o) if o == t.changes() || !v.has_news() => (None, o),
                _ => (Some(t.snapshot(snapshot::MAX_LINES, snapshot::MAX_BYTES)), t.changes()),
            });
            texts.push(text);
            now.push((v.id(), changes))
        }
        let bytes: usize = texts.iter().flatten().map(|t| t.len()).sum();
        r.written = now;
        r.saved_at = Some(Instant::now());
        if bytes > 0 {
            r.bytes = bytes
        }
        drop(r);
        let e = Entry {
            id, title: t.automatic_title(), name: t.name.borrow().clone(), color: t.color.get(), pinned: t.pinned.get(), tab_group: t.group.borrow().clone(),
            layout: t.splits.tree().map_or(Panes::One(0), |tree| layout(&tree, &panes)), panes: panes.iter().map(saved_pane).collect(),
            updated: unix_now(), closed: None, group: String::new(), order: 0, by_app: false,
        };
        (e, texts)
    }

    /// Lo que se cierra a la vez, antes de terminar sus shells. Vuelve cuando está escrito.
    pub fn close(&self, tabs: &[Rc<Tab>], by_app: bool) {
        tabs.iter().for_each(|t| t.record.borrow_mut().stop());
        let Some(s) = self.store().filter(|_| self.on.get()) else { return };
        let group = s.new_id();
        let mut all = Vec::new();
        for t in tabs.iter().filter(|t| worth(t) && !t.record.borrow().done) {
            let (e, texts) = self.capture(t, &s);
            all.push((Entry { closed: Some(e.updated), group: group.clone(), order: all.len(), by_app, ..e }, texts));
            t.record.borrow_mut().done = true
        }
        self.write(all, s)
    }
    /// Un panel de una división cerrado aparte queda como pestaña propia.
    pub fn close_pane(&self, v: &TerminalView, t: &Tab) {
        let Some(s) = self.store().filter(|_| self.on.get() && (v.session().used() || v.restored())) else { return };
        let now = unix_now();
        let e = Entry {
            id: s.new_id(), title: v.title(), name: None, color: t.color.get(), pinned: false, tab_group: t.group.borrow().clone(), layout: Panes::One(0), panes: vec![saved_pane(v)],
            updated: now, closed: Some(now), group: s.new_id(), order: 0, by_app: false,
        };
        let text = v.session().with(|t| t.snapshot(snapshot::MAX_LINES, snapshot::MAX_BYTES));
        self.write(vec![(e, vec![Some(text)])], s)
    }
    fn write(&self, all: Vec<(Entry, Vec<Option<String>>)>, s: Arc<Store>) {
        if !all.is_empty() {
            self.failed(self.now(move || all.iter().map(|(e, t)| s.save(e, t)).collect::<Vec<_>>().into_iter().collect()));
            self.prune()
        }
    }

    /// La entrada pasa a ser la de esta pestaña y sale del histórico.
    pub fn adopt(&self, t: &Tab, e: &Entry) {
        let Some(s) = self.store() else { return };
        if !self.on.get() {
            return self.delete(&e.id);
        }
        let mut r = t.record.borrow_mut();
        r.id = Some(e.id.clone());
        r.written = t.panes().iter().map(|v| (v.id(), v.session().with(|t| t.changes()))).collect();
        let open = Entry { closed: None, by_app: false, group: String::new(), order: 0, updated: unix_now(), ..e.clone() };
        self.write(vec![(open, r.written.iter().map(|_| None).collect())], s)
    }
    /// Una cerrada; las abiertas, aquí o en otra copia de la app, no se tocan.
    pub fn delete(&self, id: &str) {
        if let Some(s) = self.store() {
            let id = id.to_string();
            self.failed(self.now(move || s.reopenable(&id).map_or(Ok(()), |_| s.delete(&id))))
        }
    }
    pub fn clear(&self) {
        if let Some(s) = self.store() {
            self.failed(self.now(move || s.clear()))
        }
    }
}
fn saved_pane(v: &TerminalView) -> SavedPane {
    SavedPane { directory: v.directory(), command: v.session().with(|t| t.last_command().map(Into::into)) }
}
/// Las divisiones, con cada panel por su posición.
pub fn layout(t: &SplitTree, panes: &[TerminalView]) -> Panes {
    match t {
        SplitTree::Leaf(id) => Panes::One(panes.iter().position(|v| v.id() == *id).unwrap_or(0)),
        SplitTree::Split { axis, ratio, a, b, .. } => {
            Panes::Split { axis: *axis, ratio: ratio.clamp(0.05, 0.95), a: layout(a, panes).into(), b: layout(b, panes).into() }
        }
    }
}
pub fn tree(p: &Panes, panes: &[TerminalView]) -> SplitTree {
    match p {
        Panes::One(i) => SplitTree::Leaf(panes[*i].id()),
        Panes::Split { axis, ratio, a, b } => SplitTree::join(*axis, *ratio, tree(a, panes), tree(b, panes)),
    }
}
