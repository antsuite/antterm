//! Avisa de lo que pasa en las pestañas que no se están mirando: aviso del sistema y marca en la pestaña.
//! Uno por panel; el nuevo sustituye al anterior.
use crate::view::TerminalView;
use crate::window::Tab;
use crate::App;
use antterm_core::notify::{asked, finished, Mark, Notice, Pace};
use antterm_core::config::Config;
use antterm_core::Event;
use gtk::{gio, glib, prelude::*};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Pane {
    pace: Pace,
    /// Lo último que pidió un programa antes de que tocara enseñarlo.
    pending: Option<glib::SourceId>,
    shown: bool,
}
impl Pane {
    fn stop(&mut self) {
        if let Some(t) = self.pending.take() {
            t.remove()
        }
    }
}
type Deliver = Rc<dyn Fn(&App, &Notice, u64)>;
type Withdraw = Rc<dyn Fn(&App, u64)>;

pub struct Notifier {
    panes: RefCell<HashMap<u64, Pane>>,
    /// Las pruebas las sustituyen: nunca envían nada.
    pub deliver: RefCell<Deliver>,
    pub withdraw: RefCell<Withdraw>,
    pub is_front: RefCell<Rc<dyn Fn(&gtk::ApplicationWindow) -> bool>>,
}
/// Con el proceso: tras un cuelgue, un aviso viejo no debe llevar a otro panel.
pub fn key(pane: u64) -> String {
    format!("{}-{pane}", std::process::id())
}
impl Default for Notifier {
    fn default() -> Self {
        Notifier {
            panes: RefCell::default(),
            deliver: RefCell::new(Rc::new(|a, n, pane| {
                let g = gio::Notification::new(&n.title);
                g.set_body(Some(&n.body));
                g.set_icon(&gio::ThemedIcon::new("dev.antterm.app"));
                g.set_default_action_and_target_value("app.show-pane", Some(&key(pane).to_variant()));
                a.gtk.send_notification(Some(&key(pane)), &g)
            })),
            withdraw: RefCell::new(Rc::new(|a, pane| a.gtk.withdraw_notification(&key(pane)))),
            is_front: RefCell::new(Rc::new(|w| w.is_active())),
        }
    }
}
fn find(a: &App, pane: u64) -> Option<(Rc<Tab>, TerminalView)> {
    a.all_tabs().into_iter().find_map(|t| t.panes().into_iter().find(|v| v.id() == pane).map(|v| (t, v)))
}
impl Notifier {
    fn is_watched(&self, t: &Tab) -> bool {
        let front = self.is_front.borrow().clone();
        t.window().is_some_and(|w| w.current().is_some_and(|c| std::ptr::eq(&*c, t)) && front(&w.win))
    }
    pub fn handle(&self, a: &Rc<App>, t: &Rc<Tab>, v: &TerminalView, e: Event) {
        if self.is_watched(t) {
            return;
        }
        let (id, c) = (v.id(), v.config());
        match e {
            Event::Finished(e) => {
                let name = t.name.borrow().clone();
                if let Some(n) = finished(&e, name.as_deref(), c.notify_after()) {
                    self.panes.borrow_mut().entry(id).or_default().stop();
                    self.show(a, &n, id)
                }
            }
            Event::Notify { title, body } if c.program_notifications => {
                let n = asked(title.as_deref(), &body, &t.title());
                let left = {
                    let mut panes = self.panes.borrow_mut();
                    let p = panes.entry(id).or_default();
                    p.stop();
                    p.pace.hold(Instant::now())
                };
                if left.is_zero() {
                    return self.show(a, &n, id);
                }
                let app = Rc::downgrade(a);
                // GLib redondea hacia abajo: un milisegundo más, para no llegar antes de tiempo.
                let timer = glib::timeout_add_local_once(left + Duration::from_millis(1), move || {
                    let Some(a) = app.upgrade() else { return };
                    if let Some(p) = a.notifier.panes.borrow_mut().get_mut(&id) {
                        p.pending = None;
                        p.pace.hold(Instant::now());
                    }
                    a.notifier.show(&a, &n, id)
                });
                self.panes.borrow_mut().entry(id).or_default().pending = Some(timer)
            }
            _ => {}
        }
    }
    fn show(&self, a: &App, n: &Notice, id: u64) {
        let Some((t, _)) = find(a, id).filter(|(t, _)| !self.is_watched(t)) else { return };
        // Un fallo sin ver no lo tapa lo que venga después.
        if t.mark.get() != Some(Mark::Failed) {
            t.set_mark(Some(n.mark))
        }
        self.panes.borrow_mut().entry(id).or_default().shown = true;
        let deliver = self.deliver.borrow().clone();
        deliver(a, n, id)
    }
    /// Se está mirando: ya no hace falta avisar.
    pub fn seen(&self, a: &App, t: &Tab) {
        if !self.is_watched(t) {
            return;
        }
        if t.mark.get().is_some() {
            t.set_mark(None)
        }
        t.panes().iter().for_each(|v| self.clear(a, v.id()))
    }
    fn clear(&self, a: &App, id: u64) {
        let shown = self.panes.borrow_mut().get_mut(&id).is_some_and(|p| {
            p.stop();
            std::mem::take(&mut p.shown)
        });
        if shown {
            let withdraw = self.withdraw.borrow().clone();
            withdraw(a, id)
        }
    }
    /// Cambió la configuración: lo desactivado deja de esperar y, sin ningún aviso, tampoco hay marcas.
    pub fn apply(&self, a: &App, c: &Config) {
        if !c.program_notifications {
            self.panes.borrow_mut().values_mut().for_each(Pane::stop)
        }
        if c.program_notifications || c.command_notifications {
            return;
        }
        for t in a.all_tabs() {
            if t.mark.get().is_some() {
                t.set_mark(None)
            }
            t.panes().iter().for_each(|v| self.clear(a, v.id()))
        }
    }
    /// El panel se cierra.
    pub fn forget(&self, a: &App, v: &TerminalView) {
        self.clear(a, v.id());
        self.panes.borrow_mut().remove(&v.id());
    }
    /// Al pulsar el aviso. Si el panel ya no existe, solo trae la app.
    pub fn open(&self, a: &App, target: &str) {
        let pane = target.strip_prefix(&format!("{}-", std::process::id())).and_then(|p| p.parse().ok());
        let Some((t, v)) = pane.and_then(|p| find(a, p)) else {
            return a.current().iter().for_each(|w| w.win.present());
        };
        if let Some(w) = t.window() {
            w.win.present();
            t.reveal(&v);
            w.select(&t);
            self.seen(a, &t)
        }
    }
}
