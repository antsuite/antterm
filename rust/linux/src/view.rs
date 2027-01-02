//! Un panel: sesión, dibujo y entrada.
use crate::draw::{self, rect, rgba, CursorKind, FontSet, RowKey, Style};
use crate::ui;
use crate::window::Launch;
use antterm_core::history::short_directory;
use antterm_core::config::unescape;
use antterm_core::input::{ALT, CMD, CTRL, SHIFT};
use antterm_core::*;
use antterm_core::t;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod cards;
mod files;
mod input;
mod clipboard;
mod pointer;
mod render;
mod search;

pub use input::{shortcut, tells_end};

pub enum ViewEvent {
    Action(String),
    Changed,
    Focused,
    Exited,
    /// El usuario borró la pantalla.
    Cleared,
    /// Un editor de terminal, en esa carpeta: se abre en un panel nuevo.
    Run(Vec<String>, Option<String>),
    /// Acabó un comando o un programa pide un aviso.
    Notice(Event),
}
type Hook = Rc<dyn Fn(&TerminalView, ViewEvent)>;

thread_local! {
    /// Los avisos llegan de otros hilos, que solo conocen el identificador del panel.
    static VIEWS: RefCell<HashMap<u64, glib::WeakRef<TerminalView>>> = RefCell::default();
}
fn on_main(id: u64, f: impl FnOnce(&TerminalView) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(v) = VIEWS.with_borrow(|m| m.get(&id).and_then(|w| w.upgrade())) {
            f(&v)
        }
    })
}
struct Handler {
    id: u64,
    queued: Arc<AtomicBool>,
}
impl SessionHandler for Handler {
    fn output(&self) {
        if !self.queued.swap(true, Ordering::AcqRel) {
            on_main(self.id, |v| {
                v.imp().queued.store(false, Ordering::Release);
                v.refresh_search_soon();
                v.queue_draw();
                v.note_change()
            })
        }
    }
    fn event(&self, e: Event) {
        on_main(self.id, move |v| v.handle(e))
    }
    fn exit(&self, code: i32) {
        on_main(self.id, move |v| v.exited(code))
    }
}

/// Fila ya dibujada. Se guarda por su línea absoluta: al desplazarse, solo cambia de sitio.
struct Row {
    key: RowKey,
    node: Option<gsk::RenderNode>,
    dirty: bool,
}
/// Lo que enseña el último fotograma.
struct Shown {
    view: Layout,
    cards: Vec<cards::Spot>,
    /// Alto de la rejilla en píxeles físicos.
    area: i32,
}
/// Espera tras el último movimiento: puede venir la inercia, u otro paso de un ratón que no avisa de que termina.
pub const SETTLE: Duration = Duration::from_millis(200);
/// Dos clics más separados no cuentan como doble clic.
pub const CLICKS: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
struct Drag {
    anchor: GridPoint,
    origin: (f64, f64),
    unit: u32,
}

pub struct SearchBar {
    root: gtk::Box,
    pub entry: gtk::SearchEntry,
    label: gtk::Label,
}

#[derive(Default)]
pub struct ViewImp {
    id: Cell<u64>,
    session: OnceCell<Arc<Session>>,
    queued: Arc<AtomicBool>,
    hook: RefCell<Option<Hook>>,
    config: RefCell<Rc<Config>>,
    theme: RefCell<Option<Theme>>,
    font: RefCell<Option<Rc<FontSet>>>,
    font_size: Cell<f64>,
    rows: RefCell<HashMap<usize, Row>>,
    shown: RefCell<Option<Shown>>,
    style: RefCell<Option<Style>>,
    grid: Cell<(usize, usize)>,
    pub title: RefCell<String>,
    restored: Cell<bool>,
    cleared: Cell<bool>,
    last_directory: RefCell<Option<String>>,
    pub exited: Cell<bool>,
    pub failed_to_start: Cell<bool>,
    started: Cell<Option<Instant>>,
    siblings: Cell<bool>,
    changing: Cell<bool>,
    blink: RefCell<Option<glib::SourceId>>,
    blink_on: Cell<bool>,
    focus_reported: Cell<bool>,
    last_bell: Cell<Option<Instant>>,
    // Entrada
    im: OnceCell<gtk::IMMulticontext>,
    /// Compone lo que `im` deja pasar: el de Wayland de algunas versiones de GTK no resuelve las teclas muertas.
    compose: OnceCell<gtk::IMContextSimple>,
    preedit: RefCell<String>,
    im_area: Cell<Option<(i32, i32)>>,
    in_key: Cell<bool>,
    typed: RefCell<String>,
    pressed: RefCell<HashSet<u32>>,
    button: Cell<Option<u32>>,
    last_cell: Cell<Option<(usize, usize)>>,
    pointer: Cell<(f64, f64)>,
    drag: Cell<Option<Drag>>,
    last_click: Cell<Option<(Instant, (f64, f64), u32)>>,
    autoscroll: RefCell<Option<glib::SourceId>>,
    line_rest: Cell<f64>,
    pixel_rest: Cell<f64>,
    settle: RefCell<Option<glib::SourceId>>,
    glide: RefCell<Option<gtk::TickCallbackId>>,
    hover: Cell<u16>,
    cards: cards::Cards,
    files: files::Files,
    // Búsqueda
    overlay: glib::WeakRef<gtk::Overlay>,
    search: RefCell<Option<SearchBar>>,
    result: Cell<antterm_core::search::SearchStatus>,
    refresh: RefCell<Option<glib::SourceId>>,
}

#[glib::object_subclass]
impl ObjectSubclass for ViewImp {
    const NAME: &'static str = "AntTerminalView";
    type Type = TerminalView;
    type ParentType = gtk::Widget;
}
impl ObjectImpl for ViewImp {
    fn dispose(&self) {
        self.obj().shutdown();
        while let Some(c) = self.obj().first_child() {
            c.unparent()
        }
    }
}
impl WidgetImpl for ViewImp {
    fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
        let min = if o == gtk::Orientation::Horizontal { 60 } else { 30 };
        (min, min, -1, -1)
    }
    fn size_allocate(&self, w: i32, h: i32, _: i32) {
        self.obj().relayout(w, h);
        let mut c = self.obj().first_child();
        while let Some(p) = c {
            if let Some(p) = p.downcast_ref::<gtk::Popover>() {
                p.present()
            }
            c = p.next_sibling()
        }
    }
    fn snapshot(&self, snap: &gtk::Snapshot) {
        self.obj().draw(snap, self.obj().pixel_shift())
    }
}

glib::wrapper! {
    pub struct TerminalView(ObjectSubclass<ViewImp>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn mods_of(s: gdk::ModifierType) -> u8 {
    let bit = |m, b| if s.contains(m) { b } else { 0 };
    bit(gdk::ModifierType::SHIFT_MASK, SHIFT) | bit(gdk::ModifierType::ALT_MASK, ALT) | bit(gdk::ModifierType::CONTROL_MASK, CTRL) | bit(gdk::ModifierType::SUPER_MASK, CMD)
}
impl TerminalView {
    pub fn new(config: Rc<Config>, l: Launch) -> std::io::Result<Self> {
        let Launch { directory, font_size, command, restore } = l;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let v: Self = glib::Object::builder().property("focusable", true).property("hexpand", true).property("vexpand", true).build();
        let i = v.imp();
        i.id.set(NEXT.fetch_add(1, Ordering::Relaxed));
        VIEWS.with_borrow_mut(|m| m.insert(i.id.get(), v.downgrade()));
        i.font_size.set(font_size.unwrap_or(config.font_size));
        i.grid.set((config.window_cols, config.window_rows));
        i.restored.set(restore.is_some());
        i.last_directory.replace(directory.clone());
        i.started.set(Some(Instant::now()));
        i.blink_on.set(true);
        let theme = config.theme(ui::is_dark());
        let command = command.or_else(|| config.command.as_ref().map(|c| vec!["/bin/sh".into(), "-c".into(), format!("exec {c}")]));
        let o = SessionOptions {
            command, directory: directory.or_else(|| config.working_directory.clone()), cols: config.window_cols, rows: config.window_rows,
            scrollback: config.scrollback_lines, cards: config.command_cards, restore, ..Default::default()
        };
        let (colors, shape, blink, cards) = (theme.colors.clone(), config.cursor_style, config.cursor_blink, config.command_cards);
        let session = Session::start(o, Handler { id: i.id.get(), queued: i.queued.clone() }, move |t| {
            t.set_base_colors(colors);
            t.set_default_cursor(shape, blink);
            t.set_cards_visible(cards)
        })?;
        let _ = i.session.set(session);
        i.theme.replace(Some(theme));
        i.config.replace(config);
        v.update_font();
        v.set_cursor_from_name(Some("text"));
        v.update_property(&[gtk::accessible::Property::Label(t!("terminal.label"))]);
        v.connect_input();
        Ok(v)
    }
    pub fn id(&self) -> u64 {
        self.imp().id.get()
    }
    pub fn session(&self) -> &Arc<Session> {
        self.imp().session.get().unwrap()
    }
    /// Trae contenido de una sesión anterior.
    pub fn restored(&self) -> bool {
        self.imp().restored.get()
    }
    /// Algo que guardar además de lo que ya traía.
    pub fn has_news(&self) -> bool {
        self.imp().cleared.get() || self.session().used()
    }
    /// La última carpeta conocida: al terminar el shell ya no se le puede preguntar.
    pub fn directory(&self) -> Option<String> {
        if let Some(d) = self.session().working_directory() {
            self.imp().last_directory.replace(Some(d));
        }
        self.imp().last_directory.borrow().clone()
    }
    /// El que puso el programa o, si no, el programa y la carpeta.
    pub fn title(&self) -> String {
        let t = self.imp().title.borrow().clone();
        if !t.is_empty() {
            return t;
        }
        let parts: Vec<_> = [self.session().foreground_name(), self.directory().map(|d| short_directory(&d))].into_iter().flatten().collect();
        if parts.is_empty() { "antTerm".into() } else { parts.join(" — ") }
    }
    pub fn config(&self) -> Rc<Config> {
        self.imp().config.borrow().clone()
    }
    pub fn font_size(&self) -> f64 {
        self.imp().font_size.get()
    }
    pub fn background(&self) -> u32 {
        self.session().with(|t| t.colors().background)
    }
    pub fn grid(&self) -> (usize, usize) {
        self.imp().grid.get()
    }
    pub fn set_hook(&self, f: impl Fn(&TerminalView, ViewEvent) + 'static) {
        self.imp().hook.replace(Some(Rc::new(f)));
    }
    fn emit(&self, e: ViewEvent) {
        let h = self.imp().hook.borrow().clone();
        if let Some(h) = h {
            h(self, e)
        }
    }
    pub fn set_overlay(&self, o: &gtk::Overlay) {
        self.imp().overlay.set(Some(o))
    }
    /// Con varios paneles, los que no tienen el foco se atenúan.
    pub fn set_siblings(&self, s: bool) {
        self.imp().siblings.set(s);
        self.queue_draw()
    }
    /// Deja de usar la vista: cierra el proceso.
    pub fn shutdown(&self) {
        let i = self.imp();
        self.cancel_search_refresh();
        i.hook.replace(None);
        for s in [i.blink.take(), i.autoscroll.take()].into_iter().flatten() {
            s.remove()
        }
        self.stop_glide();
        self.stop_settle();
        self.stop_tick();
        // Entre los dos se retienen, y con la vista, todo su historial.
        if let Some(im) = i.im.get() {
            im.set_client_widget(gtk::Widget::NONE)
        }
        VIEWS.with_borrow_mut(|m| m.remove(&i.id.get()));
        if let Some(s) = i.session.get() {
            if !i.exited.get() {
                s.terminate()
            }
        }
    }

    // --- Geometría

    fn device_scale(&self) -> f64 {
        self.native().and_then(|n| n.surface()).map_or(self.scale_factor() as f64, |s| s.scale())
    }
    pub fn font(&self) -> Rc<FontSet> {
        self.imp().font.borrow().clone().unwrap()
    }
    pub fn font_is_fixed(&self) -> bool {
        self.font().is_fixed()
    }
    fn update_font(&self) {
        let (i, c) = (self.imp(), self.config());
        let f = FontSet::new(self.create_pango_context(), &c.font_family, i.font_size.get(), self.device_scale(), c.cell_height_adjust);
        self.session().with(|t| t.set_metrics(cards::metrics(&f)));
        i.font.replace(Some(Rc::new(f)));
        i.rows.borrow_mut().clear();
        self.forget_headers();
        i.shown.replace(None);
    }
    /// Márgenes en píxeles físicos.
    fn pad(&self) -> (i32, i32) {
        let (c, s) = (self.config(), self.font().scale);
        ((c.padding_x * s).round() as i32, (c.padding_y * s).round() as i32)
    }
    /// Tamaño necesario para una rejilla, en unidades lógicas.
    pub fn content_size(&self, cols: usize, rows: usize) -> (i32, i32) {
        let ((w, h), c) = (self.font().cell(), self.config());
        ((cols as f64 * w + 2.0 * c.padding_x).ceil() as i32, (rows as f64 * h + 2.0 * c.padding_y).ceil() as i32)
    }
    fn relayout(&self, w: i32, h: i32) {
        if w < 2 || h < 2 {
            return;
        }
        if (self.device_scale() - self.font().scale).abs() > 0.001 {
            self.update_font()
        }
        let (f, c, i) = (self.font(), self.config(), self.imp());
        let fit = |total: i32, pad: f64, cell: f64| ((total as f64 - 2.0 * pad) / cell + 1e-6).max(0.0) as usize;
        let (cw, ch) = f.cell();
        let grid = (fit(w, c.padding_x, cw).max(2), fit(h, c.padding_y, ch).max(1));
        if grid != i.grid.get() {
            i.grid.set(grid);
            i.result.set(Default::default());
            self.refresh_search_soon();
            self.forget_files()
        }
        let px = (f.cw as usize, f.ch as usize);
        if self.session().with(|t| (t.cols(), t.rows()) != grid || t.cell_pixels != px) {
            self.session().resize(grid.0, grid.1, px)
        }
        self.queue_draw()
    }

    pub fn apply(&self, c: Rc<Config>) {
        let i = self.imp();
        if c.font_size != i.config.borrow().font_size {
            i.font_size.set(c.font_size)
        }
        let theme = c.theme(ui::is_dark());
        self.session().with(|t| {
            t.set_base_colors(theme.colors.clone());
            t.set_default_cursor(c.cursor_style, c.cursor_blink);
            t.set_cards_visible(c.command_cards)
        });
        if !c.command_cards {
            self.forget_description()
        }
        i.theme.replace(Some(theme));
        i.config.replace(c);
        self.refresh_search_soon();
        self.update_font();
        self.relayout(self.width(), self.height());
        self.restart_blink();
        self.emit(ViewEvent::Changed)
    }
    /// Cambio claro/oscuro del escritorio.
    pub fn appearance_changed(&self) {
        self.apply(self.config());
        let r = self.session().with(|t| {
            if t.modes().color_scheme_reports {
                t.report_color_scheme()
            }
            t.take_responses()
        });
        self.session().write(r)
    }

    // --- Foco y parpadeo

    fn is_active(&self) -> bool {
        self.is_focus() && self.root().and_downcast::<gtk::Window>().is_some_and(|w| w.is_active())
    }
    pub fn focus_changed(&self) {
        let (i, f) = (self.imp(), self.is_active());
        self.restart_blink();
        self.queue_draw();
        if i.focus_reported.replace(f) == f {
            return;
        }
        if let Some(im) = i.im.get() {
            if f {
                im.focus_in()
            } else {
                im.focus_out();
                i.pressed.borrow_mut().clear();
                i.cards.kept_key.set(None)
            }
        }
        if self.session().with(|t| t.modes().focus_events) {
            self.session().write(if f { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() })
        }
    }
    fn restart_blink(&self) {
        let i = self.imp();
        i.blink_on.set(true);
        if let Some(s) = i.blink.take() {
            s.remove()
        }
        if !self.is_active() {
            return;
        }
        let v = self.downgrade();
        let id = glib::timeout_add_local(Duration::from_millis(600), move || {
            let Some(v) = v.upgrade() else { return glib::ControlFlow::Break };
            let blinks = v.session().with(|t| t.cursor_style().1 && t.modes().cursor_visible);
            let i = v.imp();
            if blinks || !i.blink_on.get() {
                i.blink_on.set(!i.blink_on.get());
                v.queue_draw()
            }
            glib::ControlFlow::Continue
        });
        i.blink.replace(Some(id));
    }

    // --- Avisos de la sesión

    fn handle(&self, e: Event) {
        let i = self.imp();
        match e {
            Event::Title(t) => {
                i.title.replace(t);
                self.emit(ViewEvent::Changed)
            }
            Event::Bell => {
                if i.last_bell.get().is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
                    i.last_bell.set(Some(Instant::now()));
                    self.display().beep()
                }
            }
            Event::Clipboard(s) => self.clipboard().set_text(&s),
            Event::ColorsChanged => {
                self.emit(ViewEvent::Changed);
                self.queue_draw()
            }
            Event::Finished(_) | Event::Notify { .. } => self.emit(ViewEvent::Notice(e)),
            Event::WorkingDirectory(_) => {} // se consulta al sistema, sin depender del shell
        }
    }
    fn exited(&self, code: i32) {
        let i = self.imp();
        i.exited.set(true);
        // Un fallo inmediato (p. ej. un comando inexistente) se deja a la vista.
        if code != 0 && i.started.get().is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            i.failed_to_start.set(true);
            let m = format!("\r\n\x1b[0;33m{}\x1b[0m", t!("terminal.exited", code = code));
            self.session().with(|t| t.feed(m.as_bytes()));
            self.queue_draw()
        } else {
            self.emit(ViewEvent::Exited)
        }
    }

    // --- Acciones

    pub fn perform(&self, name: &str, arg: &str) -> bool {
        let with = |f: &dyn Fn(&mut Terminal)| self.session().with(|t| f(t));
        let page = self.grid().1.saturating_sub(1).max(1) as isize;
        let step = arg.parse().unwrap_or(1.0);
        if name.starts_with("scroll_") {
            self.stop_glide()
        }
        match name {
            "copy_to_clipboard" => {
                if let Some(s) = self.session().with(|t| t.selected_text()) {
                    self.clipboard().set_text(&s)
                } else if let Some(id) = self.selected_card() {
                    self.act(CardAction::CopyOutput, id)
                }
            }
            "paste_from_clipboard" => self.paste_from(&self.clipboard()),
            "select_all" => with(&|t| t.select_all()),
            "increase_font_size" => self.set_font_size(self.font_size() + step),
            "decrease_font_size" => self.set_font_size(self.font_size() - step),
            "reset_font_size" => self.set_font_size(self.config().font_size),
            "clear_screen" | "reset" => {
                with(&|t| if name == "reset" { t.full_reset() } else { t.clear_all() });
                self.refresh_search_soon();
                self.imp().cleared.set(true);
                self.emit(ViewEvent::Cleared)
            }
            "scroll_to_top" => with(&|t| t.scroll_view(isize::MAX / 2)),
            "scroll_to_bottom" => with(&|t| t.scroll_to_bottom()),
            "scroll_page_up" => with(&|t| t.scroll_view(page)),
            "scroll_page_down" => with(&|t| t.scroll_view(-page)),
            "text" => self.send_text(&unescape(arg)),
            "previous_command" => self.select_card(-1),
            "next_command" => self.select_card(1),
            "previous_error" => self.step_error(-1),
            "next_error" => self.step_error(1),
            "start_search" => self.start_search(),
            "navigate_search" => self.navigate(if arg == "previous" { 1 } else { -1 }),
            _ => return false,
        }
        self.queue_draw();
        true
    }
    fn set_font_size(&self, s: f64) {
        self.imp().font_size.set(s.clamp(4.0, 200.0));
        self.update_font();
        self.relayout(self.width(), self.height())
    }
}
