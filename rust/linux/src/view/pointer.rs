use super::*;

impl TerminalView {
    // --- Ratón

    /// Columna dibujada y píxeles físicos desde la esquina de la rejilla; puede quedar fuera de ella.
    pub(super) fn place(&self, p: (f64, f64)) -> (usize, i32, i32) {
        let (f, pad) = (self.font(), self.pad());
        let (x, y) = ((p.0 * f.scale).floor() as i32 - pad.0, (p.1 * f.scale).floor() as i32 - pad.1);
        ((x.max(0) / f.cw) as usize, x, y)
    }
    /// Celda más cercana, para seleccionar.
    fn point(&self, t: &Terminal, p: (f64, f64), rectangular: bool) -> GridPoint {
        let (col, _, y) = self.place(p);
        match t.hit(col, y) {
            // Un rectángulo sigue al ratón aunque la fila acabe antes, como la del comando.
            Hit::Cell(p) | Hit::Gap(p) if rectangular => {
                let from = t.layout().rows.iter().find(|r| r.line == p.line).map_or(0, |r| r.from);
                GridPoint::new(p.line, (col + from).min(t.cols() - 1))
            }
            Hit::Cell(p) | Hit::Gap(p) => p,
            // La primera fila bajo la cabecera o, si no se ve, la última de encima.
            Hit::Header { card, col } => {
                let l = t.layout();
                let y = l.frames.iter().find(|f| f.card == card).and_then(|f| f.header).unwrap_or(0);
                let row = l.rows.iter().find(|r| r.y > y).or(l.rows.last());
                row.map_or(GridPoint::new(t.view_top(), 0), |r| GridPoint::new(r.line, (r.from + col).min(t.cols() - 1)))
            }
        }
    }
    /// Celda con texto bajo el puntero, para los enlaces.
    pub(super) fn cell_at(&self, t: &Terminal, p: (f64, f64)) -> Option<GridPoint> {
        let (col, _, y) = self.place(p);
        if let Hit::Cell(p) = t.hit(col, y) { Some(p) } else { None }
    }
    /// Celda y píxel de la pantalla del programa bajo el puntero. Las filas pueden estar dibujadas en otra altura.
    fn screen_place(&self, t: &Terminal, p: (f64, f64)) -> ((usize, usize), (usize, usize)) {
        let (f, (col, x, y)) = (self.font(), self.place(p));
        let cell = t.screen_cell(col, y);
        let (line, own) = (t.first_abs() + t.scrollback_count() + cell.1, cell.1 as i32 * f.ch);
        let (from, top) = t.layout().rows.iter().find(|r| r.line == line).map_or((0, own), |r| (r.from as i32, r.y));
        (cell, ((x + from * f.cw).max(0) as usize, (y + own - top).max(0) as usize))
    }
    /// Envía el evento al programa si pidió el ratón. Mayús lo reserva para seleccionar.
    pub(super) fn report(&self, kind: MouseKind, button: u32, p: (f64, f64), s: gdk::ModifierType) -> bool {
        let i = self.imp();
        let reserved = if kind == MouseKind::Release { i.button.get().is_none() } else { s.contains(gdk::ModifierType::SHIFT_MASK) };
        if i.exited.get() || reserved {
            return false;
        }
        let sent = self.session().with(|t| {
            if t.modes().mouse == MouseMode::Off || !t.at_bottom() {
                return None;
            }
            let (cell, px) = self.screen_place(t, p);
            Some((cell, t.encode_mouse(kind, button, mods_of(s), cell, px)))
        });
        let Some((cell, bytes)) = sent else { return false };
        if kind == MouseKind::Motion && i.last_cell.replace(Some(cell)) == Some(cell) {
            return true;
        }
        self.session().write(bytes);
        true
    }
    pub fn mouse_down(&self, button: u32, p: (f64, f64), s: gdk::ModifierType) {
        let i = self.imp();
        self.grab_focus();
        self.stop_glide();
        i.pointer.set(p);
        if button == 1 && s.contains(gdk::ModifierType::CONTROL_MASK) {
            let (url, place) = self.session().with(|t| self.cell_at(t, p).map_or((None, None), |c| (t.url_at(c), t.place_at(c))));
            // Un enlace a un archivo de este equipo se abre en el editor, si existe.
            if let Some(u) = url.as_ref().filter(|u| !u.starts_with("file://")) {
                return self.open_url(u);
            }
            if place.is_some_and(|p| self.click_file(p, url.clone())) {
                return;
            }
            if let Some(u) = url {
                return self.open_url(&u);
            }
        }
        let near = |o: (f64, f64)| (o.0 - p.0).abs() < 5.0 && (o.1 - p.1).abs() < 5.0;
        let n = i.last_click.get().filter(|(t, o, _)| button == 1 && t.elapsed() < CLICKS && near(*o)).map_or(1, |c| c.2 % 3 + 1);
        if button == 1 && self.press_button(p, n > 1) {
            return i.last_click.set(Some((Instant::now(), p, n)));
        }
        let code = match button {
            1 => 0,
            2 => 1,
            3 => 2,
            _ => return,
        };
        if self.report(MouseKind::Press, code, p, s) {
            return i.button.set(Some(code));
        }
        match button {
            2 => self.paste_from(&self.primary_clipboard()),
            3 => self.context_menu(p),
            _ => {
                self.deselect();
                i.last_click.set(Some((Instant::now(), p, n)));
                let drag = self.session().with(|t| {
                    let point = self.point(t, p, s.contains(gdk::ModifierType::ALT_MASK));
                    let mut drag = Drag { anchor: point, origin: p, unit: n };
                    if let (true, Some(sel)) = (s.contains(gdk::ModifierType::SHIFT_MASK), t.selection) {
                        drag.anchor = sel.anchor;
                        t.selection = Some(Selection::new(sel.anchor, point));
                        return drag;
                    }
                    t.selection = match n {
                        2 => Some(t.word_selection(point)),
                        3 => Some(t.line_selection(point)),
                        _ => None,
                    };
                    drag
                });
                i.drag.set(Some(drag));
                self.queue_draw()
            }
        }
    }
    pub fn mouse_dragged(&self, p: (f64, f64), s: gdk::ModifierType) {
        let i = self.imp();
        i.pointer.set(p);
        if let Some(b) = i.button.get() {
            self.report(MouseKind::Motion, b, p, s);
            return;
        }
        if i.drag.get().is_none() {
            return;
        }
        let rectangular = s.contains(gdk::ModifierType::ALT_MASK);
        self.extend_selection(rectangular);
        let outside = |v: &Self| v.imp().pointer.get().1 < 0.0 || v.imp().pointer.get().1 > v.height() as f64;
        if outside(self) && i.autoscroll.borrow().is_none() {
            let v = self.downgrade();
            let id = glib::timeout_add_local(Duration::from_millis(40), move || {
                let Some(v) = v.upgrade() else { return glib::ControlFlow::Break };
                if !outside(&v) || v.imp().drag.get().is_none() {
                    v.imp().autoscroll.replace(None);
                    return glib::ControlFlow::Break;
                }
                let up = v.imp().pointer.get().1 < 0.0;
                v.session().with(|t| t.scroll_view(if up { 1 } else { -1 }));
                v.extend_selection(rectangular);
                glib::ControlFlow::Continue
            });
            i.autoscroll.replace(Some(id));
        }
    }
    fn extend_selection(&self, rectangular: bool) {
        let i = self.imp();
        let Some(d) = i.drag.get() else { return };
        let at = i.pointer.get();
        self.session().with(|t| {
            let p = self.point(t, at, rectangular);
            if d.unit == 1 && p == d.anchor && (at.0 - d.origin.0).abs() < self.font().cell().0 / 2.0 {
                return;
            }
            t.selection = Some(if d.unit == 1 {
                Selection { rectangular, ..Selection::new(d.anchor, p) }
            } else {
                let grow = |q| if d.unit == 2 { t.word_selection(q) } else { t.line_selection(q) };
                let (a, b) = (grow(d.anchor), grow(p));
                if p < d.anchor { Selection::new(a.end(), b.start()) } else { Selection::new(a.start(), b.end()) }
            })
        });
        self.queue_draw()
    }
    pub fn mouse_up(&self, s: gdk::ModifierType) {
        let i = self.imp();
        // Puede venir otro clic: hasta entonces, el botón tampoco se mueve.
        let clicks = || CLICKS.max(Duration::from_millis(self.settings().gtk_double_click_time().max(0) as u64));
        if let Some(b) = i.cards.pressed.take() {
            self.release_button(b);
            return self.follow_soon(clicks());
        }
        let drag = i.drag.take();
        if let Some(a) = i.autoscroll.take() {
            a.remove()
        }
        let selected = drag.filter(|_| {
            self.session().with(|t| {
                if t.selection.is_some() {
                    t.keep_view()
                }
                t.selection.is_some()
            })
        });
        if drag.is_some() {
            // Tras un clic puede venir otro en el mismo sitio: hasta entonces, el texto no se mueve.
            self.follow_soon(if selected.is_some_and(|d| d.unit == 1) { SETTLE } else { clicks() });
            self.pointer_released(s)
        }
        if let Some(b) = i.button.get() {
            self.report(MouseKind::Release, b, i.pointer.get(), s);
            i.button.set(None);
            return self.pointer_released(s);
        }
        if selected.is_some() {
            if let Some(text) = self.session().with(|t| t.selected_text()) {
                // Como es habitual en Linux, lo seleccionado queda para el botón central.
                self.primary_clipboard().set_text(&text);
                if self.config().copy_on_select {
                    self.clipboard().set_text(&text)
                }
            }
        }
    }
    pub(super) fn open_url(&self, u: &str) {
        let w = self.root().and_downcast::<gtk::Window>();
        // Un enlace OSC 8 puede apuntar a cualquier esquema; solo se abren los habituales.
        match u.split(':').next().unwrap_or("").to_lowercase().as_str() {
            "http" | "https" | "mailto" => gtk::UriLauncher::new(u).launch(w.as_ref(), gio::Cancellable::NONE, |_| {}),
            "file" => gtk::FileLauncher::new(Some(&gio::File::for_uri(u))).open_containing_folder(w.as_ref(), gio::Cancellable::NONE, |_| {}),
            _ => self.display().beep(),
        }
    }
    /// Un trackpad da píxeles y mueve la vista píxel a píxel; una rueda da pasos de tres filas. `dy > 0`, hacia abajo.
    pub fn scroll(&self, dy: f64, unit: gdk::ScrollUnit, s: gdk::ModifierType) {
        let (i, f, touch) = (self.imp(), self.font(), unit == gdk::ScrollUnit::Surface);
        self.stop_glide();
        let bytes = self.session().with(|t| {
            let m = t.modes().clone();
            let reports = !matches!(m.mouse, MouseMode::Off | MouseMode::X10) && !s.contains(gdk::ModifierType::SHIFT_MASK) && t.at_bottom();
            if touch && !reports && !t.is_alt() {
                let n = whole(&i.pixel_rest, -dy * f.scale);
                t.scroll_px(n);
                return (n != 0).then(Vec::new);
            }
            let n = whole(&i.line_rest, if touch { -dy / f.cell().1 } else { -dy * 3.0 });
            if n == 0 {
                return None; // aún no llega a moverse
            }
            if reports {
                let (cell, px) = self.screen_place(t, i.pointer.get());
                let one = t.encode_mouse(MouseKind::Press, if n > 0 { 64 } else { 65 }, mods_of(s), cell, px);
                return Some(one.repeat(n.unsigned_abs().min(20) as usize));
            }
            if t.is_alt() {
                let one = t.encode(&KeyInput::new(if n > 0 { Key::Up } else { Key::Down }, 0));
                return Some(if m.alt_scroll { one.repeat(n.unsigned_abs().min(50) as usize) } else { Vec::new() });
            }
            t.scroll_view(n as isize);
            Some(Vec::new())
        });
        if touch || bytes.is_some() {
            self.stop_settle()
        }
        if let Some(b) = bytes {
            self.session().write(b);
            self.queue_draw()
        }
    }
    pub(super) fn stop_settle(&self) {
        if let Some(s) = self.imp().settle.take() {
            s.remove()
        }
    }
    /// Un roce no puede dejar la vista a unos píxeles del final, sin cursor y sin seguir la salida.
    pub fn follow_soon(&self, wait: Duration) {
        self.stop_settle();
        let v = self.downgrade();
        let id = glib::timeout_add_local_once(wait, move || {
            if let Some(v) = v.upgrade() {
                v.imp().settle.take();
                v.follow_if_close()
            }
        });
        self.imp().settle.replace(Some(id));
    }
    fn follow_if_close(&self) {
        // Con el botón pulsado, la vista no se mueve bajo el puntero: se vuelve a mirar al soltarlo.
        if self.imp().drag.get().is_some() || self.imp().cards.pressed.get().is_some() {
            return;
        }
        let follow = self.session().with(|t| {
            let follow = !t.at_bottom() && t.should_follow();
            if follow {
                t.scroll_to_bottom()
            }
            follow
        });
        if follow {
            self.imp().pixel_rest.set(0.0);
            self.queue_draw()
        }
    }
    /// Quien corta la inercia puede dejar la vista a unos píxeles del final: siempre se vuelve a mirar.
    pub(super) fn stop_glide(&self) {
        if let Some(g) = self.imp().glide.take() {
            g.remove();
            self.follow_soon(SETTLE)
        }
    }
    /// Inercia. GTK da la velocidad al levantar los dedos (píxeles lógicos por segundo) y cada vista frena por su cuenta; se usa
    /// la misma curva que en sus listas.
    pub fn glide(&self, speed: f64) {
        const FRICTION: f64 = 4.0;
        const STILL: f64 = 10.0;
        /// Filas que debe mover el propio gesto desde el final: GTK da velocidades muy altas a roces de 1 o 2 píxeles.
        const MIN_FLICK: f64 = 0.5;
        self.stop_glide();
        // Un roce, o un gesto que ni con la inercia se alejaría una fila, no la lleva: vuelve al final.
        let (up, row) = ((-speed / FRICTION * self.font().scale) as i64, self.font().ch as i64);
        let still = self.session().with(|t| t.at_bottom() || t.touch_distance().is_some_and(|d| {
            (d.abs() as f64) < MIN_FLICK * row as f64 || (d + up).abs() < row
        }));
        if still || speed.abs() < STILL {
            return;
        }
        self.stop_settle();
        let (start, done, left) = (Cell::new(None), Cell::new(0.0), Cell::new(None));
        let id = self.add_tick_callback(move |v, clock| {
            let i = v.imp();
            let t0 = start.get().unwrap_or(clock.frame_time());
            start.set(Some(t0));
            let slow = (-FRICTION * (clock.frame_time() - t0) as f64 / 1e6).exp();
            let to = speed / FRICTION * (1.0 - slow);
            let n = whole(&i.pixel_rest, -(to - done.replace(to)) * v.font().scale);
            let (moved, ended) = v.session().with(|t| {
                let top = |t: &Terminal| t.layout().rows.first().map(|r| (r.line, r.y));
                let from = top(t);
                // Si otra cosa movió la vista (una tecla, una búsqueda), manda ella.
                if left.get().is_some_and(|l| l != from) {
                    return (true, false);
                }
                t.scroll_px(n);
                left.set(Some(top(t)));
                (false, t.at_bottom() || n != 0 && top(t) == from || speed.abs() * slow < STILL)
            });
            v.queue_draw();
            if !moved && !ended {
                return glib::ControlFlow::Continue;
            }
            i.glide.take();
            if ended { v.follow_if_close() } else { v.follow_soon(SETTLE) }
            glib::ControlFlow::Break
        });
        self.imp().glide.replace(Some(id));
    }
    fn context_menu(&self, p: (f64, f64)) {
        let (items, file) = (self.card_items(p), self.file_items(p));
        let m = gtk::PopoverMenu::from_model(Some(&ui::context_menu(&self.config(), &items, file)));
        for (title, _, reason) in items {
            ui::explain(m.upcast_ref(), title, reason)
        }
        m.set_parent(self);
        m.set_has_arrow(false);
        m.set_halign(gtk::Align::Start);
        m.set_pointing_to(Some(&gdk::Rectangle::new(p.0 as i32, p.1 as i32, 1, 1)));
        // La acción elegida se ejecuta después de cerrarse.
        m.connect_closed(|m| {
            let m = m.clone();
            glib::idle_add_local_once(move || m.unparent());
        });
        m.popup()
    }
}

/// Suma un movimiento y devuelve su parte entera; el resto queda para el siguiente.
fn whole(rest: &Cell<f64>, delta: f64) -> i64 {
    let total = rest.get() + delta;
    rest.set(total.fract());
    total as i64
}
