//! La barra de pestañas, arriba o en vertical.
use crate::ui;
use crate::window::{Group, Tab, Window};
use antterm_core::groups::{drop_target, group_target, Row, Target};
use antterm_core::notify::Mark;
use antterm_core::TabColor;
use antterm_core::t;
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub struct TabBar {
    pub root: gtk::ScrolledWindow,
    list: gtk::Box,
    items: RefCell<Vec<Item>>,
    window: Weak<Window>,
    vertical: Cell<bool>,
    headers: RefCell<Vec<Header>>,
    renaming: RefCell<Option<(What, gtk::Entry)>>,
    dragging: RefCell<Option<What>>,
    /// La que estaba elegida al pulsar: sigue a la vista hasta soltar, para que nada se mueva bajo el puntero.
    held: RefCell<Option<Weak<Tab>>>,
    /// Dónde empezó el gesto. El segundo clic de un doble clic es para lo mismo, aunque ahí haya ya otra cosa.
    pressed: RefCell<Option<What>>,
    /// El gesto actual ya movió algo: no es un clic.
    moved: Cell<bool>,
    /// Último punto del arrastre, a lo largo de la lista.
    drop: RefCell<Option<(What, f64)>>,
    /// A mitad de un arrastre.
    busy: Cell<bool>,
}
/// Una pestaña o la cabecera de un grupo.
#[derive(Clone)]
enum What {
    Tab(Weak<Tab>),
    Group(String),
}
impl PartialEq for What {
    fn eq(&self, o: &What) -> bool {
        match (self, o) {
            (What::Tab(a), What::Tab(b)) => a.ptr_eq(b),
            (What::Group(a), What::Group(b)) => a == b,
            _ => false,
        }
    }
}
/// Dónde cae lo que se arrastra. En un grupo entero, su sitio y dónde va la marca.
enum Landing {
    Tab(Target),
    Group(usize, f64),
}
struct Header {
    key: String,
    root: gtk::Box,
    label: gtk::Label,
    mark: gtk::Label,
}
struct Item {
    tab: Weak<Tab>,
    root: gtk::Box,
    /// La línea del título.
    line: gtk::Box,
    label: gtk::Label,
    branch: gtk::DrawingArea,
    detail: gtk::Label,
    mark: gtk::Label,
}
fn is(w: &Weak<Tab>, t: &Rc<Tab>) -> bool {
    std::ptr::eq(w.as_ptr(), Rc::as_ptr(t))
}

impl TabBar {
    pub fn new(window: Weak<Window>) -> Rc<TabBar> {
        let list = gtk::Box::builder().css_classes(["ant-tabs"]).accessible_role(gtk::AccessibleRole::TabList).build();
        list.update_property(&[gtk::accessible::Property::Label(t!("menu.tabs"))]);
        let root = gtk::ScrolledWindow::builder().child(&list).build();
        let b = Rc::new(TabBar {
            root, list, items: RefCell::default(), window, vertical: Cell::new(false), renaming: RefCell::default(), headers: RefCell::default(), dragging: RefCell::default(), held: RefCell::default(), pressed: RefCell::default(), moved: Cell::default(), drop: RefCell::default(), busy: Cell::default(),
        });
        let click = gtk::GestureClick::builder().button(0).build();
        let me = Rc::downgrade(&b);
        click.connect_pressed(move |g, n, x, y| {
            let Some(b) = me.upgrade() else { return };
            b.press(g.current_button(), n, x, y)
        });
        let me = Rc::downgrade(&b);
        click.connect_released(move |g, n, _, _| {
            if let Some(b) = me.upgrade().filter(|_| g.current_button() == 1) {
                b.release(n)
            }
        });
        b.list.add_controller(click.clone());
        let drag = gtk::GestureDrag::new();
        let me = Rc::downgrade(&b);
        drag.connect_drag_begin(move |_, x, y| {
            if let Some(b) = me.upgrade() {
                b.moved.set(false);
                b.dragging.replace(b.at(x, y).filter(|_| !b.on_button(x, y)));
            }
        });
        let me = Rc::downgrade(&b);
        drag.connect_drag_update(move |g, dx, dy| {
            let (Some(b), Some((x, y))) = (me.upgrade(), g.start_point()) else { return };
            if !b.moved.get() && dx.hypot(dy) < 4.0 || b.renaming.borrow().is_some() {
                return;
            }
            let what = b.dragging.borrow().clone();
            if what.is_some() {
                b.moved.set(true);
                b.busy.set(true)
            }
            match what {
                Some(What::Tab(t)) => t.upgrade().iter().for_each(|t| b.drag(t, x + dx, y + dy)),
                Some(What::Group(k)) => b.drag_group(&k, x + dx, y + dy),
                None => {}
            }
        });
        let me = Rc::downgrade(&b);
        drag.connect_cancel(move |_, _| {
            if let Some(b) = me.upgrade() {
                b.drop.take();
            }
        });
        let me = Rc::downgrade(&b);
        drag.connect_end(move |_, _| me.upgrade().iter().for_each(|b| b.drag_ended()));
        b.list.add_controller(drag.clone());
        drag.group_with(&click);
        b
    }
    pub fn set_vertical(&self, on: bool) {
        self.vertical.set(on);
        self.list.set_orientation(if on { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
        if on { self.list.add_css_class("vertical") } else { self.list.remove_css_class("vertical") }
        let (h, v) = if on { (gtk::PolicyType::Never, gtk::PolicyType::Automatic) } else { (gtk::PolicyType::External, gtk::PolicyType::Never) };
        self.root.set_policy(h, v);
        self.root.set_size_request(if on { 120 } else { -1 }, -1);
        self.reload()
    }
    /// En vertical, siempre; arriba, solo si dice algo que el título de la ventana no diga.
    pub fn is_needed(&self) -> bool {
        let tabs = self.window.upgrade().map(|w| w.tabs.borrow().clone()).unwrap_or_default();
        self.vertical.get() || tabs.len() > 1 || self.renaming.borrow().is_some() || tabs.iter().any(|t| t.is_marked())
    }
    fn is_editing(&self, w: &What) -> bool {
        self.renaming.borrow().as_ref().is_some_and(|(r, _)| r == w)
    }
    pub fn is_renaming(&self, t: &Rc<Tab>) -> bool {
        self.is_editing(&What::Tab(Rc::downgrade(t)))
    }
    pub fn renaming_group(&self) -> Option<String> {
        match self.renaming.borrow().as_ref()? {
            (What::Group(k), _) => Some(k.clone()),
            _ => None,
        }
    }
    pub fn is_dragging(&self) -> bool {
        self.busy.get()
    }
    pub fn is_held(&self, t: &Rc<Tab>) -> bool {
        self.held.borrow().as_ref().is_some_and(|h| is(h, t))
    }
    pub fn drag_ended(&self) {
        // El destino, con la barra como se ve: al soltar puede esconderse la que se elegía antes.
        let end = self.drop.take().and_then(|(what, p)| Some((self.target(&what, p)?, what)));
        self.clear_marks();
        let held = self.held.take().and_then(|t| t.upgrade());
        let dragged = self.busy.replace(false);
        let Some(w) = self.window.upgrade() else { return };
        if held.is_some_and(|t| w.is_tucked(&t)) {
            self.reload()
        }
        match end {
            Some((Landing::Tab(to), What::Tab(t))) => t.upgrade().iter().for_each(|t| w.drop_on(t, &to)),
            Some((Landing::Group(to, _), What::Group(k))) => w.move_group(&k, to),
            _ => {}
        }
        if dragged {
            w.regroup_if_needed()
        }
    }

    // --- Contenido

    pub fn reload(&self) {
        let Some(w) = self.window.upgrade() else { return };
        // El campo del nombre se conserva: al rehacer la lista perdería el foco y lo escrito.
        let entry = self.renaming.borrow().as_ref().map(|r| r.1.clone());
        if entry.is_some() {
            self.items.borrow_mut().retain(|i| {
                let open = i.tab.upgrade().is_some_and(|t| w.tabs.borrow().iter().any(|x| Rc::ptr_eq(x, &t)));
                if !open {
                    self.list.remove(&i.root)
                }
                open
            });
            return self.update_titles();
        }
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c)
        }
        let (tabs, current, vertical) = (w.tabs.borrow().clone(), w.current(), self.vertical.get());
        let loose = tabs.iter().filter(|t| t.key.borrow().is_none()).count();
        let pinned = tabs[..loose].iter().filter(|t| t.pinned.get()).count();
        if vertical && pinned > 0 {
            self.list.append(&gtk::Label::builder().label(t!("tabs.pinned_heading")).xalign(0.0).css_classes(["heading"]).build())
        }
        let mut items = Vec::new();
        let mut add_item = |t: &Rc<Tab>| {
            let item = self.item(t, current.as_ref().is_some_and(|c| Rc::ptr_eq(c, t)));
            item.root.set_visible(!w.is_tucked(t));
            self.list.append(&item.root);
            items.push(item)
        };
        for (i, t) in tabs[..loose].iter().enumerate() {
            if i == pinned && i > 0 {
                self.list.append(&gtk::Separator::new(if vertical { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical }))
            }
            add_item(t)
        }
        let mut headers = Vec::new();
        for g in w.groups() {
            let h = self.header(&g);
            self.list.append(&h.root);
            headers.push(h);
            tabs[loose..].iter().filter(|t| t.key.borrow().as_ref() == Some(&g.key)).for_each(&mut add_item)
        }
        self.items.replace(items);
        self.headers.replace(headers);
        let add = gtk::Button::builder().has_frame(false).focus_on_click(false).tooltip_text(t!("menu.new_tab")).build();
        add.update_property(&[gtk::accessible::Property::Label(t!("menu.new_tab"))]);
        let inside = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        inside.append(&ui::icon("add"));
        if vertical {
            inside.append(&gtk::Label::new(Some(t!("menu.new_tab"))))
        }
        add.set_child(Some(&inside));
        add.set_action_target_value(Some(&"new_tab".to_variant()));
        add.set_action_name(Some("app.do"));
        self.list.append(&add);
        self.root.set_visible(self.is_needed())
    }
    fn header(&self, g: &Group) -> Header {
        let root = gtk::Box::builder().spacing(3).css_classes(["group"]).tooltip_text(&g.detail).accessible_role(gtk::AccessibleRole::Button).build();
        root.update_state(&[gtk::accessible::State::Expanded(Some(!g.folded))]);
        let label = gtk::Label::builder().label(&g.name).xalign(0.0).hexpand(self.vertical.get()).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        if !self.vertical.get() {
            label.set_width_chars((g.name.chars().count() as i32).min(8));
            label.set_max_width_chars(18)
        }
        root.append(&ui::icon(if g.folded { "right" } else { "down" }));
        root.append(&label);
        if g.folded {
            root.append(&gtk::Label::builder().label(g.count.to_string()).css_classes(["count"]).build())
        }
        let mark = gtk::Label::builder().css_classes(["mark"]).build();
        root.append(&mark);
        let h = Header { key: g.key.clone(), root, label, mark };
        describe_group(&h, g);
        h
    }
    fn item(&self, t: &Rc<Tab>, selected: bool) -> Item {
        let title = t.title();
        let root = gtk::Box::builder().spacing(6).css_classes(["tab"]).accessible_role(gtk::AccessibleRole::Tab).build();
        root.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
        if selected {
            root.add_css_class("selected")
        }
        if let Some(c) = t.color.get() {
            root.add_css_class(&format!("tab-{}", c.id()))
        }
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if t.pinned.get() {
            line.append(&ui::icon("pin"))
        }
        let label = gtk::Label::builder().label(&title).css_classes(["title"]).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        if !self.vertical.get() {
            label.set_width_chars(10);
            label.set_max_width_chars(24);
            root.set_hexpand(false);
            root.set_size_request(130, -1)
        }
        line.append(&label);
        let mark = gtk::Label::builder().css_classes(["mark"]).build();
        line.append(&mark);
        let below = gtk::Box::builder().spacing(2).css_classes(["detail"]).visible(self.vertical.get()).build();
        let (branch, detail) = (ui::icon("branch"), gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build());
        below.append(&branch);
        below.append(&detail);
        let lines = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
        lines.append(&line);
        lines.append(&below);
        root.append(&lines);
        if !t.pinned.get() {
            let close = gtk::Button::builder().child(&ui::icon("close")).has_frame(false).focus_on_click(false).valign(gtk::Align::Center).tooltip_text(t!("menu.close_tab")).build();
            close.update_property(&[gtk::accessible::Property::Label(t!("menu.close_tab"))]);
            let (w, tab) = (self.window.clone(), Rc::downgrade(t));
            close.connect_clicked(move |_| {
                if let (Some(w), Some(t)) = (w.upgrade(), tab.upgrade()) {
                    w.close_tab(&t)
                }
            });
            root.append(&close)
        }
        let i = Item { tab: Rc::downgrade(t), root, line, label, branch, detail, mark };
        describe(&i, t);
        i
    }
    /// Sin rehacer la barra: un clic a medias en ella se perdería.
    pub fn update_marks(&self) {
        self.items.borrow().iter().for_each(|i| i.tab.upgrade().iter().for_each(|t| describe(i, t)));
        let groups = self.window.upgrade().map(|w| w.groups()).unwrap_or_default();
        self.headers.borrow().iter().for_each(|h| groups.iter().filter(|g| g.key == h.key).for_each(|g| describe_group(h, g)))
    }
    pub fn update_titles(&self) {
        for i in self.items.borrow().iter() {
            if let Some(t) = i.tab.upgrade() {
                let title = t.title();
                if i.label.text() != title {
                    i.label.set_text(&title);
                    describe(i, &t)
                }
            }
        }
    }
    fn on_button(&self, x: f64, y: f64) -> bool {
        self.list.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|w| w.is::<gtk::Button>() || w.ancestor(gtk::Button::static_type()).is_some())
    }
    fn at(&self, x: f64, y: f64) -> Option<What> {
        let p = gtk::graphene::Point::new(x as f32, y as f32);
        let inside = |w: &gtk::Box| w.is_visible() && w.compute_bounds(&self.list).is_some_and(|b| b.contains_point(&p));
        let tab = self.items.borrow().iter().find(|i| inside(&i.root)).map(|i| What::Tab(i.tab.clone()));
        tab.or_else(|| self.headers.borrow().iter().find(|h| inside(&h.root)).map(|h| What::Group(h.key.clone())))
    }
    /// Dónde está la cabecera de un grupo, respecto a `to`. Para las pruebas.
    pub fn group_spot(&self, key: &str, to: &impl IsA<gtk::Widget>) -> Option<gtk::graphene::Rect> {
        self.headers.borrow().iter().find(|h| h.key == key)?.root.compute_bounds(to)
    }
    /// Dónde está una pestaña y si la barra es vertical, respecto a `to`. Para las pruebas.
    pub fn spot(&self, t: &Rc<Tab>, to: &impl IsA<gtk::Widget>) -> Option<(gtk::graphene::Rect, bool)> {
        let items = self.items.borrow();
        let i = items.iter().find(|i| is(&i.tab, t))?;
        Some((i.root.compute_bounds(to)?, self.vertical.get()))
    }
    /// Desplaza lo justo para que la pestaña elegida se vea entera.
    pub fn reveal(&self, t: &Rc<Tab>) {
        let Some((b, vertical)) = self.spot(t, &self.list) else { return };
        let (a, from, to) = if vertical { (self.root.vadjustment(), b.y(), b.y() + b.height()) } else { (self.root.hadjustment(), b.x(), b.x() + b.width()) };
        a.clamp_page(from as f64, to as f64)
    }

    // --- Ratón

    pub fn pressed(&self, t: &Rc<Tab>, clicks: i32) {
        if clicks == 2 {
            return self.begin_rename(t);
        }
        self.end_rename(true);
        if let Some(w) = self.window.upgrade() {
            w.select(t)
        }
    }
    pub fn press(&self, button: u32, clicks: i32, x: f64, y: f64) {
        let Some(mut what) = self.at(x, y).filter(|w| !self.is_editing(w)) else { return };
        if button == 1 && !self.on_button(x, y) {
            if clicks == 2 {
                what = self.pressed.borrow().clone().unwrap_or(what)
            }
            self.pressed.replace(Some(what.clone()));
            self.held.replace(self.window.upgrade().and_then(|w| w.current()).map(|t| Rc::downgrade(&t)));
        }
        match (button, what) {
            // La × es un botón: elegir aquí la pestaña lo quitaría antes de que llegue su clic.
            (1, What::Tab(t)) if !self.on_button(x, y) => t.upgrade().iter().for_each(|t| self.pressed(t, clicks)),
            (1, What::Group(_)) => self.end_rename(true),
            (3, What::Tab(t)) => t.upgrade().iter().for_each(|t| self.menu(t, x, y)),
            (3, What::Group(k)) => self.group_menu(&k, x, y),
            _ => {}
        }
    }
    /// Una cabecera actúa al soltar: hasta entonces puede ser un arrastre.
    pub fn release(&self, clicks: i32) {
        let what = self.pressed.borrow().clone();
        if let Some(What::Group(k)) = what.filter(|w| !self.moved.get() && !self.is_editing(w)) {
            self.clicked_group(&k, clicks)
        }
    }
    /// Principio, final y centro a lo largo de la barra. None mientras no se haya colocado.
    fn extent(&self, w: &gtk::Box) -> Option<(f64, f64)> {
        let b = w.compute_bounds(&self.list)?;
        let (a, n) = if self.vertical.get() { (b.y(), b.height()) } else { (b.x(), b.width()) };
        (n > 0.0).then_some((a as f64, (a + n) as f64))
    }
    /// Lo que se ve, en orden. None mientras no se haya colocado.
    fn rows(&self) -> Option<Vec<Row>> {
        let mut rows = Vec::new();
        for (n, i) in self.items.borrow().iter().enumerate().filter(|(_, i)| i.root.is_visible()) {
            let (start, end) = self.extent(&i.root)?;
            rows.push(Row { start, end, tab: Some(n), group: i.tab.upgrade().and_then(|t| t.key.borrow().clone()) })
        }
        for h in self.headers.borrow().iter() {
            let (start, end) = self.extent(&h.root)?;
            rows.push(Row { start, end, tab: None, group: Some(h.key.clone()) })
        }
        rows.sort_by(|a, b| a.start.total_cmp(&b.start));
        Some(rows)
    }
    fn target(&self, what: &What, p: f64) -> Option<Landing> {
        let (w, rows) = (self.window.upgrade()?, self.rows()?);
        match what {
            What::Tab(t) => {
                let from = self.items.borrow().iter().position(|i| i.tab.ptr_eq(t))?;
                drop_target(&w.slots(), &rows, from, p, w.by_repository.get()).map(Landing::Tab)
            }
            What::Group(k) => group_target(&rows, k, p).map(|(to, line)| Landing::Group(to, line)),
        }
    }
    fn each_row(&self, mut f: impl FnMut(&gtk::Box)) {
        self.items.borrow().iter().for_each(|i| f(&i.root));
        self.headers.borrow().iter().for_each(|h| f(&h.root))
    }
    fn clear_marks(&self) {
        self.each_row(|r| ["drop-onto", "drop-before", "drop-after", "dragged"].iter().for_each(|c| r.remove_css_class(c)))
    }
    /// Mientras se arrastra nada cambia de sitio: solo se marca dónde caería.
    fn drag_to(&self, what: What, x: f64, y: f64) {
        let p = if self.vertical.get() { y } else { x };
        self.clear_marks();
        let end = self.target(&what, p);
        {
            let (items, headers) = (self.items.borrow(), self.headers.borrow());
            let root = |w: &What| match w {
                What::Tab(t) => items.iter().find(|i| i.tab.ptr_eq(t)).map(|i| i.root.clone()),
                What::Group(k) => headers.iter().find(|h| h.key == *k).map(|h| h.root.clone()),
            };
            root(&what).iter().for_each(|r| r.add_css_class("dragged"));
            let line = match &end {
                Some(Landing::Tab(Target::Onto(n))) => {
                    items[*n].root.add_css_class("drop-onto");
                    None
                }
                Some(Landing::Tab(Target::Into(k))) => {
                    root(&What::Group(k.clone())).iter().for_each(|r| r.add_css_class("drop-onto"));
                    None
                }
                Some(Landing::Tab(Target::Between { line, .. }) | Landing::Group(_, line)) => Some(*line),
                None => None,
            };
            if let Some(line) = line {
                let rows: Vec<_> = items.iter().map(|i| &i.root).chain(headers.iter().map(|h| &h.root)).filter(|r| r.is_visible()).filter_map(|r| Some((r, self.extent(r)?))).collect();
                let before = rows.iter().find(|r| r.1 .0 == line).map(|r| (r.0, "drop-before"));
                before.or_else(|| rows.iter().find(|r| r.1 .1 == line).map(|r| (r.0, "drop-after"))).iter().for_each(|(r, c)| r.add_css_class(c))
            }
        }
        self.drop.replace(Some((what, p)));
    }
    /// Si se ve una marca de destino. Para las pruebas.
    pub fn shows(&self, class: &str) -> bool {
        let mut any = false;
        self.each_row(|r| any |= r.has_css_class(class));
        any
    }
    pub fn drag(&self, t: &Rc<Tab>, x: f64, y: f64) {
        self.drag_to(What::Tab(Rc::downgrade(t)), x, y)
    }
    pub fn drag_group(&self, key: &str, x: f64, y: f64) {
        self.drag_to(What::Group(key.into()), x, y)
    }
    pub fn clicked_group(&self, key: &str, clicks: i32) {
        // El segundo clic deshace el plegado del primero.
        self.window.upgrade().iter().for_each(|w| w.toggle_fold(key));
        if clicks == 2 {
            self.begin_rename_group(key)
        }
    }
    fn group_menu(&self, key: &str, x: f64, y: f64) {
        let Some(w) = self.window.upgrade() else { return };
        let Some(g) = w.groups().into_iter().find(|g| g.key == key) else { return };
        let (menu, m, end) = (gio::Menu::new(), gio::Menu::new(), gio::Menu::new());
        m.append(Some(if g.folded { t!("tabs.unfold") } else { t!("tabs.fold") }), Some("tab.fold"));
        if !w.by_repository.get() {
            m.append(Some(t!("tabs.rename")), Some("tab.rename"));
            m.append(Some(t!("tabs.ungroup")), Some("tab.ungroup"))
        }
        end.append(Some(t!("tabs.close_all")), Some("tab.close"));
        menu.append_section(None, &m);
        menu.append_section(None, &end);
        let group = gio::SimpleActionGroup::new();
        for name in ["fold", "rename", "ungroup", "close"] {
            let a = gio::SimpleAction::new(name, None);
            let (w, key) = (self.window.clone(), key.to_string());
            a.connect_activate(move |_, _| {
                let Some(w) = w.upgrade() else { return };
                match name {
                    "fold" => w.toggle_fold(&key),
                    "rename" => later(&w, { let key = key.clone(); move |w| w.bar.begin_rename_group(&key) }),
                    "ungroup" => w.ungroup(&key),
                    _ => w.close_group(&key),
                }
            });
            group.add_action(&a)
        }
        self.popup(&menu, &group, x, y)
    }
    fn menu(&self, t: &Rc<Tab>, x: f64, y: f64) {
        let (menu, m) = (gio::Menu::new(), gio::Menu::new());
        m.append(Some(t!("tabs.rename")), Some("tab.rename"));
        let colors = gio::Menu::new();
        TabColor::ALL.iter().for_each(|c| colors.append(Some(c.label()), Some(&format!("tab.color::{}", c.id()))));
        let none = gio::Menu::new();
        none.append(Some(t!("tabs.no_color")), Some("tab.color::none"));
        colors.append_section(None, &none);
        m.append_submenu(Some(t!("tabs.color")), &colors);
        let groups = self.window.upgrade().filter(|w| !w.by_repository.get()).map(|w| w.groups());
        if let Some(g) = &groups {
            let (to, other) = (gio::Menu::new(), gio::Menu::new());
            for g in g {
                // `_` marcaría una letra de acceso.
                let i = gio::MenuItem::new(Some(&g.name.replace('_', "__")), None);
                i.set_action_and_target_value(Some("tab.group"), Some(&g.key.to_variant()));
                to.append_item(&i)
            }
            other.append(Some(t!("tabs.new_group")), Some("tab.newgroup"));
            if t.group.borrow().is_some() {
                other.append(Some(t!("tabs.leave_group")), Some("tab.ungroup"))
            }
            to.append_section(None, &other);
            m.append_submenu(Some(t!("tabs.move_to_group")), &to)
        }
        m.append(Some(if t.pinned.get() { t!("tabs.unpin") } else { t!("tabs.pin") }), Some("tab.pin"));
        let end = gio::Menu::new();
        end.append(Some(t!("menu.close_tab")), Some("tab.close"));
        menu.append_section(None, &m);
        menu.append_section(None, &end);

        let group = gio::SimpleActionGroup::new();
        let color = gio::SimpleAction::new_stateful("color", Some(glib::VariantTy::STRING), &t.color.get().map_or("none", |c| c.id()).to_variant());
        let own = gio::SimpleAction::new_stateful("group", Some(glib::VariantTy::STRING), &t.group.borrow().clone().unwrap_or_default().to_variant());
        for (name, a) in [("group", own), ("newgroup", gio::SimpleAction::new("newgroup", None)), ("ungroup", gio::SimpleAction::new("ungroup", None)), ("rename", gio::SimpleAction::new("rename", None)), ("pin", gio::SimpleAction::new("pin", None)), ("close", gio::SimpleAction::new("close", None)), ("color", color)] {
            let (w, tab) = (self.window.clone(), Rc::downgrade(t));
            a.connect_activate(move |_, v| {
                let (Some(w), Some(t)) = (w.upgrade(), tab.upgrade()) else { return };
                match name {
                    "rename" => later(&w, move |w| w.bar.begin_rename(&t)),
                    "newgroup" => later(&w, move |w| w.new_group(&t, None)),
                    "group" => w.set_group(&t, v.and_then(|v| v.str())),
                    "ungroup" => w.set_group(&t, None),
                    "pin" => w.set_pinned(&t, !t.pinned.get()),
                    "close" => w.close_tab(&t),
                    _ => w.set_color(&t, v.and_then(|v| v.str()).and_then(TabColor::parse)),
                }
            });
            group.add_action(&a)
        }
        self.popup(&menu, &group, x, y)
    }
    fn popup(&self, menu: &gio::Menu, group: &gio::SimpleActionGroup, x: f64, y: f64) {
        let p = gtk::PopoverMenu::from_model_full(menu, gtk::PopoverMenuFlags::NESTED);
        p.insert_action_group("tab", Some(group));
        // Fuera de la barra: su lista se rehace, y un `ScrolledWindow` no recoloca los menús que cuelgan de él.
        let Some(outer) = self.window.upgrade().map(|w| w.outer.clone()) else { return };
        p.set_parent(&outer);
        p.set_has_arrow(false);
        p.set_halign(gtk::Align::Start);
        let at = self.list.compute_point(&outer, &gtk::graphene::Point::new(x as f32, y as f32)).unwrap_or_else(gtk::graphene::Point::zero);
        p.set_pointing_to(Some(&gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
        let w = self.window.clone();
        p.connect_closed(move |p| {
            let (p, w) = (p.clone(), w.clone());
            glib::idle_add_local_once(move || {
                p.unparent();
                // El foco estaba en el menú: vuelve al terminal.
                if let Some(t) = w.upgrade().filter(|w| w.bar.entry().is_none()).and_then(|w| w.current()) {
                    t.active().grab_focus();
                }
            });
        });
        p.popup()
    }

    // --- Nombre

    pub fn begin_rename(&self, t: &Rc<Tab>) {
        self.end_rename(true);
        let place = self.items.borrow().iter().find(|i| is(&i.tab, t)).map(|i| (i.line.clone(), i.label.clone()));
        if let Some((line, label)) = place {
            self.edit(What::Tab(Rc::downgrade(t)), &line, &label, t.name.borrow().as_deref().unwrap_or(""), &t.automatic_title(), t!("tabs.name"))
        }
    }
    pub fn begin_rename_group(&self, key: &str) {
        self.end_rename(true);
        if self.window.upgrade().is_none_or(|w| w.by_repository.get()) {
            return;
        }
        let place = self.headers.borrow().iter().find(|h| h.key == key).map(|h| (h.root.clone(), h.label.clone()));
        if let Some((line, label)) = place {
            self.edit(What::Group(key.into()), &line, &label, key, key, t!("tabs.group_name"))
        }
    }
    fn edit(&self, what: What, line: &gtk::Box, label: &gtk::Label, text: &str, placeholder: &str, name: &str) {
        let entry = gtk::Entry::builder().text(text).placeholder_text(placeholder).hexpand(true).has_frame(false).width_chars(8).build();
        entry.update_property(&[gtk::accessible::Property::Label(name)]);
        line.insert_child_after(&entry, Some(label));
        label.set_visible(false);
        ui::compose(&entry);
        let (w, own) = (self.window.clone(), what.clone());
        // Solo si sigue siendo este campo: puede haberse cerrado ya, o haber otro.
        let end = move |e: &gtk::Entry, save: bool| {
            if let Some(w) = w.upgrade().filter(|w| w.bar.renaming.borrow().as_ref().is_some_and(|(t, x)| *t == own && x == e)) {
                w.bar.end_rename(save)
            }
        };
        let f = end.clone();
        entry.connect_activate(move |e| f(e, true));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let f = end.clone();
        keys.connect_key_pressed(glib::clone!(#[weak] entry, #[upgrade_or] glib::Propagation::Proceed, move |_, k, _, _| {
            if k != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            f(&entry, false);
            glib::Propagation::Stop
        }));
        entry.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(#[weak] entry, move |_| {
            // Cambiar de ventana no termina la edición; y se espera, porque aquí GTK aún está moviendo el foco.
            let f = end.clone();
            glib::idle_add_local_once(move || {
                let inside = entry.root().and_then(|r| r.focus()).is_some_and(|w| w == entry || w.is_ancestor(&entry));
                if !inside {
                    f(&entry, true)
                }
            });
        }));
        entry.add_controller(focus);
        self.renaming.replace(Some((what, entry.clone())));
        self.root.set_visible(true);
        entry.grab_focus();
    }
    pub fn end_rename(&self, save: bool) {
        let Some((what, entry)) = self.renaming.take() else { return };
        let text = entry.text();
        let focused = entry.root().and_then(|r| r.focus()).is_some_and(|w| w == entry || w.is_ancestor(&entry));
        let Some(w) = self.window.upgrade() else { return };
        if let Some(t) = w.current().filter(|_| focused) {
            t.active().grab_focus();
        }
        match what {
            What::Tab(t) if save && t.upgrade().is_some() => t.upgrade().iter().for_each(|t| w.rename(t, &text)),
            What::Group(k) if save => w.rename_group(&k, &text),
            _ => self.reload(),
        }
        w.regroup_if_needed()
    }
    /// El campo del nombre, si se está editando. Para las pruebas.
    pub fn entry(&self) -> Option<gtk::Entry> {
        self.renaming.borrow().as_ref().map(|r| r.1.clone())
    }
    /// Olvida la edición de una pestaña que se cierra.
    pub fn forget(&self, t: &Rc<Tab>) {
        if self.is_renaming(t) {
            self.end_rename(false)
        }
    }
}
/// Cuando el menú ya se ha cerrado: al hacerlo devuelve el foco y terminaría la edición.
fn later(w: &Rc<Window>, f: impl FnOnce(&Rc<Window>) + 'static) {
    let w = Rc::downgrade(w);
    glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
        if let Some(w) = w.upgrade() {
            f(&w)
        }
    });
}
fn show_mark(l: &gtk::Label, mark: Option<Mark>) {
    l.set_visible(mark.is_some());
    l.set_label(mark.map_or("", |m| m.symbol()));
    for (m, class) in [(Mark::Done, "done"), (Mark::Failed, "failed"), (Mark::Asked, "asked")] {
        if mark == Some(m) { l.add_css_class(class) } else { l.remove_css_class(class) }
    }
}
fn describe_group(h: &Header, g: &Group) {
    show_mark(&h.mark, g.mark);
    let said = g.mark.map_or(String::new(), |m| format!(", {}", m.label()));
    h.root.update_property(&[gtk::accessible::Property::Label(&(t!("tabs.group_label", name = g.name, n = g.count) + &said))])
}
fn describe(i: &Item, t: &Rc<Tab>) {
    let (title, (detail, is_branch)) = (t.title(), t.detail());
    let color = t.color.get().map_or(String::new(), |c| format!(", {}", c.label().to_lowercase()));
    i.detail.set_text(&detail);
    i.branch.set_visible(is_branch);
    i.root.set_tooltip_text(Some(&if detail.is_empty() { title.clone() } else { format!("{title}\n{detail}") }));
    let mark = t.mark.get();
    show_mark(&i.mark, mark);
    let about = if detail.is_empty() { String::new() } else { format!(", {}", if is_branch { t!("tabs.branch_label", name = detail) } else { detail.clone() }) };
    let said = mark.map_or(String::new(), |m| format!(", {}", m.label()));
    i.root.update_property(&[gtk::accessible::Property::Label(&format!("{title}{about}{said}{}{color}", if t.pinned.get() { format!(", {}", t!("tabs.pinned_label")) } else { String::new() }))])
}
