use super::*;

impl TerminalView {
    // --- Teclado

    pub(super) fn connect_input(&self) {
        let i = self.imp();
        // `compose` va sin `set_client_widget`: no lo necesita.
        let (im, compose) = (gtk::IMMulticontext::new(), gtk::IMContextSimple::new());
        im.set_client_widget(Some(self));
        for im in [im.upcast_ref::<gtk::IMContext>(), compose.upcast_ref()] {
            im.connect_commit(glib::clone!(#[weak(rename_to = v)] self, move |_, s| {
                let i = v.imp();
                i.preedit.borrow_mut().clear();
                if i.in_key.get() { i.typed.borrow_mut().push_str(s) } else { v.send_text(s) }
            }));
            im.connect_preedit_changed(glib::clone!(#[weak(rename_to = v)] self, move |im| {
                let text: String = im.preedit_string().0.into();
                // Solo se ve al final, donde se escribe.
                if !text.is_empty() {
                    v.deselect();
                    v.session().with(|t| t.scroll_to_bottom())
                }
                v.imp().preedit.replace(text);
                v.queue_draw()
            }));
            im.connect_preedit_end(glib::clone!(#[weak(rename_to = v)] self, move |_| {
                v.imp().preedit.borrow_mut().clear();
                v.queue_draw()
            }));
        }
        let _ = i.im.set(im);
        let _ = i.compose.set(compose);

        let k = gtk::EventControllerKey::new();
        // La propia tecla llega con el estado de antes de pulsarla o soltarla.
        let ctrl = |k| matches!(k, gdk::Key::Control_L | gdk::Key::Control_R);
        k.connect_key_pressed(glib::clone!(#[weak(rename_to = v)] self, #[upgrade_or] glib::Propagation::Proceed, move |c, key, _, state| {
            if ctrl(key) {
                v.pointer_stays(state | gdk::ModifierType::CONTROL_MASK)
            }
            match c.current_event().and_then(|e| e.downcast::<gdk::KeyEvent>().ok()) {
                Some(e) if !e.is_modifier() => v.key_down(key, &e),
                _ => glib::Propagation::Proceed,
            }
        }));
        k.connect_key_released(glib::clone!(#[weak(rename_to = v)] self, move |c, key, code, state| {
            v.imp().pressed.borrow_mut().remove(&code);
            if ctrl(key) {
                v.pointer_stays(state - gdk::ModifierType::CONTROL_MASK)
            }
            if v.imp().cards.kept_key.get() == Some(code) {
                return v.imp().cards.kept_key.set(None);
            }
            let Some(e) = c.current_event().and_then(|e| e.downcast::<gdk::KeyEvent>().ok()) else { return };
            if e.is_modifier() || v.imp().exited.get() || v.session().with(|t| t.kitty_flags() & 2 == 0) {
                return;
            }
            if let Some((key, shifted)) = v.translate(key, code, e.layout()) {
                v.session().send(&KeyInput { key, mods: mods_of(state), text: String::new(), shifted, action: KeyAction::Release })
            }
        }));
        k.connect_modifiers(glib::clone!(#[weak(rename_to = v)] self, #[upgrade_or] glib::Propagation::Proceed, move |_, s| {
            v.pointer_stays(s);
            glib::Propagation::Proceed
        }));
        self.add_controller(k);

        let f = gtk::EventControllerFocus::new();
        f.connect_enter(glib::clone!(#[weak(rename_to = v)] self, move |_| {
            v.focus_changed();
            // Si el foco viene de otro campo de la ventana, como el buscador, `is_focus` aún dice que no.
            glib::idle_add_local_full(glib::Priority::DEFAULT, glib::clone!(#[weak] v, #[upgrade_or] glib::ControlFlow::Break, move || {
                v.focus_changed();
                glib::ControlFlow::Break
            }));
            v.emit(ViewEvent::Focused)
        }));
        f.connect_leave(glib::clone!(#[weak(rename_to = v)] self, move |_| v.focus_changed()));
        self.add_controller(f);

        let d = gtk::GestureDrag::builder().button(0).build();
        d.connect_drag_begin(glib::clone!(#[weak(rename_to = v)] self, move |g, x, y| v.mouse_down(g.current_button(), (x, y), g.current_event_state())));
        d.connect_drag_update(glib::clone!(#[weak(rename_to = v)] self, move |g, dx, dy| {
            let (x, y) = g.start_point().unwrap_or_default();
            v.mouse_dragged((x + dx, y + dy), g.current_event_state())
        }));
        d.connect_drag_end(glib::clone!(#[weak(rename_to = v)] self, move |g, _, _| v.mouse_up(g.current_event_state())));
        self.add_controller(d);

        let m = gtk::EventControllerMotion::new();
        // Al abrir una ventana o cerrar un menú, el ratón puede estar ya encima.
        m.connect_enter(glib::clone!(#[weak(rename_to = v)] self, move |c, x, y| v.pointer_moved(Some((x, y)), c.current_event_state())));
        m.connect_motion(glib::clone!(#[weak(rename_to = v)] self, move |c, x, y| {
            let s = c.current_event_state();
            v.imp().pointer.set((x, y));
            v.pointer_moved(Some((x, y)), s);
            if v.imp().button.get().is_none() && v.imp().drag.get().is_none() && !s.contains(gdk::ModifierType::CONTROL_MASK) {
                v.report(MouseKind::Motion, 3, (x, y), s);
            }
        }));
        m.connect_leave(glib::clone!(#[weak(rename_to = v)] self, move |c| v.pointer_moved(None, c.current_event_state())));
        self.add_controller(m);

        let s = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::KINETIC);
        s.connect_scroll(glib::clone!(#[weak(rename_to = v)] self, #[upgrade_or] glib::Propagation::Proceed, move |c, _, dy| {
            v.scroll(dy, c.unit(), c.current_event_state());
            if c.unit() == gdk::ScrollUnit::Surface && !tells_end(source(c)) {
                v.follow_soon(SETTLE)
            }
            glib::Propagation::Stop
        }));
        s.connect_scroll_begin(glib::clone!(#[weak(rename_to = v)] self, move |c| {
            v.stop_glide();
            // Con los dedos apoyados no vuelve: se mira al levantarlos.
            if tells_end(source(c)) {
                v.stop_settle()
            }
        }));
        s.connect_scroll_end(glib::clone!(#[weak(rename_to = v)] self, move |_| v.follow_soon(SETTLE)));
        s.connect_decelerate(glib::clone!(#[weak(rename_to = v)] self, move |_, _, speed| v.glide(speed)));
        self.add_controller(s);

        let drop = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
        drop.set_types(&[gdk::FileList::static_type(), String::static_type()]);
        drop.connect_drop(glib::clone!(#[weak(rename_to = v)] self, #[upgrade_or] false, move |_, value, _, _| {
            if let Ok(l) = value.get::<gdk::FileList>() { v.paste(&(clipboard::quote_files(&l) + " ")) } else if let Ok(s) = value.get::<String>() { v.paste(&s) } else { return false }
            v.grab_focus();
            true
        }));
        self.add_controller(drop);
    }

    /// Tecla sin modificadores y el carácter que daría con Mayús, según la distribución activa.
    pub(super) fn translate(&self, keyval: gdk::Key, code: u32, layout: u32) -> Option<(Key, Option<char>)> {
        if let Some(k) = special(keyval) {
            return Some((k, None));
        }
        let map = self.display().map_keycode(code).unwrap_or_default();
        let at = |group: Option<i32>, level| {
            map.iter().find(|(k, _)| group.is_none_or(|g| k.group() == g) && k.level() == level).and_then(|(_, v)| v.to_unicode())
        };
        let group = Some(layout as i32);
        let mut base = at(group, 0).or_else(|| at(None, 0));
        // En distribuciones no latinas, los atajos usan la letra latina de la misma tecla.
        if base.is_some_and(|c| c.is_alphabetic() && !c.is_ascii()) {
            base = map.iter().filter(|(k, _)| k.level() == 0).filter_map(|(_, v)| v.to_unicode()).find(|c| c.is_ascii_alphabetic()).or(base)
        }
        // El teclado numérico depende de Bloq Num, no de Mayús.
        if keyval.name().is_some_and(|n| n.starts_with("KP_")) {
            base = keyval.to_unicode()
        }
        let base = base.or_else(|| keyval.to_unicode()).filter(|c| !c.is_control())?;
        Some((Key::Char(base), at(group, 1)))
    }

    fn key_down(&self, keyval: gdk::Key, e: &gdk::KeyEvent) -> glib::Propagation {
        use glib::Propagation::{Proceed, Stop};
        let i = self.imp();
        if i.exited.get() {
            self.emit(ViewEvent::Exited);
            return Stop;
        }
        let (code, m) = (e.keycode(), mods_of(e.modifier_state()));
        let translated = self.translate(keyval, code, e.layout());
        // Los atajos de las tarjetas solo lo son donde las hay: en la vista clásica o con vim, la tecla es del programa.
        let ours = |a: &String| match a.as_str() {
            "previous_command" | "next_command" => self.session().with(|t| t.cards_active()),
            "previous_error" | "next_error" => self.error_card().is_some(),
            _ => true,
        };
        if let Some(a) = translated.and_then(|(k, s)| shortcut(&self.config(), k, m, s)).filter(ours) {
            self.emit(ViewEvent::Action(a));
            return Stop;
        }
        if i.cards.kept_key.get() == Some(code) {
            return Stop;
        }
        self.restart_blink();
        self.hide_buttons();
        let had_preedit = !i.preedit.borrow().is_empty();
        if let (Some((k, _)), 0, false) = (translated, m, had_preedit) {
            if self.error_key(k) {
                i.cards.kept_key.set(Some(code));
                return Stop;
            }
        }
        if let (Some((Key::Escape, _)), 0, false, Some(id)) = (translated, m, had_preedit, self.selected_card()) {
            self.deselect();
            self.queue_draw();
            // La tarjeta puede haberse ido sin que se haya dibujado aún.
            if self.session().with(|t| t.step_card(Some(id), 0).is_some()) {
                i.cards.kept_key.set(Some(code));
                return Stop;
            }
        }
        let mut typed = String::new();
        if had_preedit || m & (CTRL | ALT | CMD) == 0 {
            // El método de entrada resuelve teclas muertas y composición.
            i.in_key.set(true);
            let compose = i.compose.get().unwrap();
            // Cada tecla la resuelve uno solo: `compose`, si ya está componiendo o si `im` no hizo nada con ella.
            let handled = compose.preedit_string().0.is_empty() && (i.im.get().unwrap().filter_keypress(e) || !i.typed.borrow().is_empty())
                || compose.filter_keypress(e);
            i.in_key.set(false);
            typed = i.typed.take();
            if !i.preedit.borrow().is_empty() || handled && typed.is_empty() {
                self.queue_draw();
                return Stop;
            }
            if had_preedit {
                self.send_text(&typed);
                return Stop;
            }
        }
        if typed.is_empty() && m & (CTRL | CMD) == 0 {
            typed.extend(keyval.to_unicode().filter(|c| !c.is_control()))
        }
        let Some((key, shifted)) = translated.or((!typed.is_empty()).then_some((Key::Char('\0'), None))) else { return Proceed };
        let action = if i.pressed.borrow_mut().insert(code) { KeyAction::Press } else { KeyAction::Repeat };
        let input = KeyInput { key, mods: m, text: typed, shifted, action };
        let out = self.session().with(|t| {
            let out = t.encode(&input);
            if !out.is_empty() {
                t.scroll_to_bottom();
                t.selection = None
            }
            out
        });
        if !out.is_empty() {
            self.deselect()
        }
        self.session().write(out);
        self.queue_draw();
        Stop
    }
    pub fn send_text(&self, s: &str) {
        if s.is_empty() || self.imp().exited.get() {
            return;
        }
        self.deselect();
        self.session().with(|t| t.scroll_to_bottom());
        self.session().write(s.as_bytes().to_vec());
        self.queue_draw()
    }
}

fn special(k: gdk::Key) -> Option<Key> {
    use gdk::Key as G;
    Some(match k {
        G::Return | G::KP_Enter | G::ISO_Enter => Key::Enter,
        G::Tab | G::ISO_Left_Tab | G::KP_Tab => Key::Tab,
        G::BackSpace => Key::Backspace,
        G::Escape => Key::Escape,
        G::Up | G::KP_Up => Key::Up,
        G::Down | G::KP_Down => Key::Down,
        G::Left | G::KP_Left => Key::Left,
        G::Right | G::KP_Right => Key::Right,
        G::Home | G::KP_Home => Key::Home,
        G::End | G::KP_End => Key::End,
        G::Page_Up | G::KP_Page_Up => Key::PageUp,
        G::Page_Down | G::KP_Page_Down => Key::PageDown,
        G::Insert | G::KP_Insert => Key::Insert,
        G::Delete | G::KP_Delete => Key::Delete,
        _ => return k.name().and_then(|n| n.strip_prefix('F')?.parse().ok()).filter(|n| (1..=20).contains(n)).map(Key::F),
    })
}
fn key_name(k: Key) -> String {
    match k {
        Key::F(n) => format!("f{n}"),
        Key::Char(' ') => "space".into(),
        Key::Char(c) => c.to_lowercase().collect(),
        k => format!("{k:?}").to_lowercase(),
    }
}
/// Busca el atajo por la tecla base o por el carácter que produce Mayús («+» en muchos teclados).
pub fn shortcut(c: &Config, key: Key, mods: u8, shifted: Option<char>) -> Option<String> {
    let find = |m, k: &str| c.keybinds.get(&KeyTrigger::new(m, k)).cloned();
    find(mods, &key_name(key)).or_else(|| {
        let s = shifted.filter(|s| matches!(key, Key::Char(_)) && mods & SHIFT != 0 && mods != SHIFT && !s.is_alphabetic())?;
        find(mods & !SHIFT, &s.to_string())
    })
}

/// Si el dispositivo avisa de que se levantan los dedos: solo entonces se puede esperar a ese aviso.
pub fn tells_end(source: Option<gdk::InputSource>) -> bool {
    source == Some(gdk::InputSource::Touchpad)
}
fn source(c: &gtk::EventControllerScroll) -> Option<gdk::InputSource> {
    c.current_event_device().map(|d| d.source())
}
