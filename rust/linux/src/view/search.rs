use super::*;

impl TerminalView {
    // --- Búsqueda

    pub(super) fn start_search(&self) {
        let i = self.imp();
        if i.search.borrow().is_none() {
            let Some(o) = i.overlay.upgrade() else { return };
            let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            root.add_css_class("ant-search");
            root.set_halign(gtk::Align::End);
            root.set_valign(gtk::Align::Start);
            let entry = gtk::SearchEntry::builder().placeholder_text(t!("terminal.find")).width_chars(18).build();
            entry.update_property(&[gtk::accessible::Property::Label(t!("terminal.find_label"))]);
            ui::compose(&entry);
            let label = gtk::Label::builder().width_chars(9).xalign(1.0).css_classes(["dim-label", "numeric"]).build();
            root.append(&entry);
            root.append(&label);
            o.add_overlay(&root);
            entry.connect_search_changed(glib::clone!(#[weak(rename_to = v)] self, move |_| v.navigate(0)));
            entry.connect_stop_search(glib::clone!(#[weak(rename_to = v)] self, move |_| v.end_search()));
            entry.connect_next_match(glib::clone!(#[weak(rename_to = v)] self, move |_| v.navigate(-1)));
            entry.connect_previous_match(glib::clone!(#[weak(rename_to = v)] self, move |_| v.navigate(1)));
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            keys.connect_key_pressed(glib::clone!(#[weak(rename_to = v)] self, #[upgrade_or] glib::Propagation::Proceed, move |_, k, _, s| {
                if !matches!(k, gdk::Key::Return | gdk::Key::KP_Enter) {
                    return glib::Propagation::Proceed;
                }
                v.navigate(if s.contains(gdk::ModifierType::SHIFT_MASK) { 1 } else { -1 });
                glib::Propagation::Stop
            }));
            entry.add_controller(keys);
            i.search.replace(Some(SearchBar { root, entry, label }));
        }
        let entry = i.search.borrow().as_ref().map(|s| s.entry.clone());
        entry.iter().for_each(|e| {
            e.grab_focus();
        })
    }
    pub fn end_search(&self) {
        let i = self.imp();
        let Some(s) = i.search.take() else { return };
        self.cancel_search_refresh();
        i.result.set(Default::default());
        self.session().with(|t| t.find_match("", 0));
        self.grab_focus();
        if let Some(o) = i.overlay.upgrade() {
            o.remove_overlay(&s.root)
        }
        self.queue_draw()
    }
    pub fn search_entry(&self) -> Option<gtk::SearchEntry> {
        self.imp().search.borrow().as_ref().map(|s| s.entry.clone())
    }

    pub fn match_count(&self) -> usize {
        self.imp().result.get().count
    }

    pub(super) fn cancel_search_refresh(&self) {
        if let Some(id) = self.imp().refresh.take() { id.remove() }
    }

    // Agrupa ráfagas de salida sin desplazar al usuario mientras lee.
    pub(super) fn refresh_search_soon(&self) {
        let i = self.imp();
        if i.refresh.borrow().is_some() || !self.search_entry().is_some_and(|e| !e.text().is_empty()) {
            return;
        }
        let view = self.downgrade();
        let id = glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if let Some(v) = view.upgrade() {
                v.imp().refresh.take();
                v.update_search(0, false)
            }
        });
        i.refresh.replace(Some(id));
    }

    pub(super) fn navigate(&self, direction: i32) {
        self.cancel_search_refresh();
        self.update_search(direction, true)
    }

    fn update_search(&self, direction: i32, reveal: bool) {
        let i = self.imp();
        let Some(entry) = self.search_entry() else { return };
        let query = entry.text();
        let result = self.session().with(|t| t.find_match(&query, direction));
        i.result.set(result);
        if let Some(s) = &*i.search.borrow() {
            let text = if result.count > 0 { format!("{}/{}", result.number, result.count) }
                else if query.is_empty() { String::new() } else { "0".into() };
            s.label.set_text(&text)
        }
        if let Some(m) = result.current.filter(|_| reveal) {
            self.stop_glide();
            self.session().with(|t| t.reveal(m.start.line))
        }
        self.queue_draw()
    }
}
