use super::*;

impl TerminalView {
    // --- Dibujo

    /// Lo que hay que correr un dibujo, menos de un píxel físico, para que empiece en uno: con escalas fraccionarias, el panel
    /// puede empezar entre dos y una línea fina saldría borrosa.
    pub(super) fn pixel_shift(&self) -> (f64, f64) {
        let Some(n) = self.native() else { return (0.0, 0.0) };
        let Some(p) = self.compute_point(&n, &graphene::Point::zero()) else { return (0.0, 0.0) };
        let (s, (x, y)) = (self.font().scale, n.surface_transform());
        let shift = |v: f64| ((v * s).round() - v * s) / s;
        (shift(p.x() as f64 + x), shift(p.y() as f64 + y))
    }
    /// `shift`: lo que se corren los marcos de las tarjetas.
    pub fn draw(&self, snap: &gtk::Snapshot, shift: (f64, f64)) {
        let i = self.imp();
        if (self.device_scale() - self.font().scale).abs() > 0.001 {
            let v = self.clone();
            glib::idle_add_local_once(move || v.relayout(v.width(), v.height()));
        }
        let (font, config) = (self.font(), self.config());
        let theme = i.theme.borrow().clone().unwrap();
        let focused = self.is_active();
        let (mut rows, mut style, mut shown) = (i.rows.borrow_mut(), i.style.borrow_mut(), i.shown.borrow_mut());
        let preedit = i.preedit.borrow().clone();
        let (mut hold, mut tick, mut done) = (false, None, None);
        // Con el cerrojo solo se calcula la disposición y se copian las filas que cambiaron.
        self.session().with(|t| {
            // Salida sincronizada (modo 2026): se mantiene el fotograma anterior, como máximo un segundo.
            if t.modes().sync_output && t.sync_started().is_some_and(|s| s.elapsed().as_secs() < 1) && shown.as_ref().is_some_and(|s| s.area == t.rows() as i32 * font.ch) {
                hold = true;
                return;
            }
            self.update_cards(t);
            let c = t.colors();
            let (fg, bg) = if t.modes().reverse_video { (c.background, c.foreground) } else { (c.foreground, c.background) };
            let new = Style {
                colors: c.clone(), fg, bg, selection: (theme.selection_background, theme.selection_foreground),
                bold_is_bright: config.bold_is_bright, hover: i.hover.get(),
            };
            if style.as_ref() != Some(&new) {
                *style = Some(new);
                rows.clear();
                self.forget_headers()
            }
            let (view, screen) = (t.layout(), t.first_abs() + t.scrollback_count());
            let hit = i.result.get().current.map(|m| Selection::new(m.start, m.end));
            let (under, error) = self.file_marks();
            let hit = hit.or(error);
            let cursor = view.cursor.filter(|_| t.modes().cursor_visible && preedit.is_empty() && (i.blink_on.get() || !focused))
                .map(|c| (c.0 as usize, if focused { CursorKind::Shape(t.cursor_style().0) } else { CursorKind::Hollow }));
            for r in &view.rows {
                let Some(line) = t.line(r.line) else { continue };
                let columns = |s: Option<Selection>| {
                    let (a, b) = t.selected_columns(&s?, r.line)?;
                    Some((a.saturating_sub(r.from), b.checked_sub(r.from)?))
                };
                let (selection, hit, under, cols) = (columns(t.selection), columns(hit), columns(under), r.to.saturating_sub(r.from));
                let cursor = cursor.filter(|_| r.line == screen + t.cursor_y());
                let cells = &line.cells[r.from.min(line.cells.len())..];
                let cells = &cells[..cols.min(cells.len())];
                let row = rows.entry(r.line).or_insert_with(|| Row { key: RowKey::default(), node: None, dirty: true });
                let k = &mut row.key;
                if k.cells != cells || (k.cols, k.selection, k.hit, k.under, k.cursor) != (cols, selection, hit, under, cursor) {
                    k.cells.clear();
                    k.cells.extend_from_slice(cells);
                    (k.cols, k.selection, k.hit, k.under, k.cursor) = (cols, selection, hit, under, cursor);
                    row.dirty = true
                }
            }
            // Se guarda como mucho una pantalla de más por cada lado.
            if let (Some(a), Some(b)) = (view.rows.first(), view.rows.last()) {
                let near = a.line.saturating_sub(t.rows()).max(t.first_abs())..=b.line + t.rows();
                rows.retain(|l, _| near.contains(l))
            }
            // Si se está leyendo el historial, donde quedará el cursor al volver abajo.
            i.im_area.set(Some(view.cursor.unwrap_or_else(|| t.cursor_at_end())));
            let now = Instant::now();
            let cards = self.card_spots(t, &view, style.as_ref().unwrap(), now);
            (tick, done) = (t.next_tick(now), self.last_done(t));
            *shown = Some(Shown { view, cards, area: t.rows() as i32 * font.ch })
        });
        if hold {
            let v = self.downgrade();
            glib::timeout_add_local_once(Duration::from_millis(20), move || v.upgrade().iter().for_each(|v| v.queue_draw()));
        } else {
            self.after_draw(tick, done)
        }
        let (Some(style), Some(Shown { view, cards, area })) = (style.as_ref(), shown.as_ref()) else { return };
        let (w, h) = (self.width() as f64, self.height() as f64);
        let (cw, ch) = font.cell();
        let cols = i.grid.get().0;
        let unit = |v: i32| v as f64 / font.scale;
        let (px, py) = (unit(self.pad().0), unit(self.pad().1));
        // Dónde deben salir las sugerencias del método de entrada.
        if let (true, Some((x, y)), Some(im)) = (focused, i.im_area.take(), i.im.get()) {
            im.set_cursor_location(&gdk::Rectangle::new((px + x as f64 * cw) as i32, (py + unit(y)) as i32, cw as i32, ch as i32))
        }
        snap.push_clip(&rect(0.0, 0.0, w, h));
        snap.append_color(&rgba(style.bg, config.background_opacity as f32), &rect(0.0, 0.0, w, h));
        snap.save();
        snap.translate(&graphene::Point::new(shift.0 as f32, shift.1 as f32));
        self.draw_frames(snap, cards, *area);
        snap.restore();
        // Solo se recorta el borde que corta una fila o una cabecera: en los demás, un glifo puede sobresalir un poco de su celda.
        let texts = || view.rows.iter().map(|r| r.y).chain(cards.iter().filter_map(|c| c.text));
        let (cut_top, cut_bottom) = (texts().any(|y| y < 0), texts().any(|y| y + font.ch > *area));
        let (top, bottom) = (if cut_top { py } else { 0.0 }, if cut_bottom { py + unit(*area) } else { h });
        if cut_top || cut_bottom {
            snap.push_clip(&rect(0.0, top, w, bottom - top))
        }
        for spot in &view.rows {
            let Some(r) = rows.get_mut(&spot.line) else { continue };
            if std::mem::take(&mut r.dirty) {
                r.node = draw::row(&font, &r.key, style)
            }
            cards::append(snap, &r.node, px, py + unit(spot.y))
        }
        self.draw_headers(snap, cards, style);
        if cut_top || cut_bottom {
            snap.pop()
        }
        // Texto en composición (teclas muertas, métodos de entrada).
        if let (false, Some((x, y))) = (preedit.is_empty(), view.cursor) {
            let mut t = Terminal::new(cols.max(2), 1, 0);
            t.feed(preedit.as_bytes());
            let n = t.cursor_x().max(1);
            let mut cells = t.line(0).unwrap().cells[..n].to_vec();
            cells.iter_mut().for_each(|c| c.set_underline(1));
            snap.save();
            snap.translate(&graphene::Point::new((px + (x as usize).min(cols - n.min(cols)) as f64 * cw) as f32, (py + unit(y)) as f32));
            snap.append_color(&rgba(style.bg, 1.0), &rect(0.0, 0.0, n as f64 * cw, ch));
            if let Some(node) = draw::row(&font, &RowKey { cells, cols: n, ..Default::default() }, style) {
                snap.append_node(node)
            }
            snap.restore()
        }
        // Posición en el historial.
        if let Some((above, total)) = view.scroll {
            let (visible, area) = (*area as f64, unit(*area));
            let len = (area * visible / total as f64).max(ch);
            let y = py + (area - len) * above as f64 / (total as f64 - visible).max(1.0);
            snap.append_color(&rgba(style.fg, 0.45), &rect(self.mark_x(cards, w), y, 5.0, len))
        }
        if i.siblings.get() && !self.is_focus() && i.search.borrow().is_none() {
            snap.append_color(&rgba(style.bg, (1.0 - config.unfocused_split_opacity) as f32), &rect(0.0, 0.0, w, h))
        }
        snap.pop();
    }

    /// Olvida las filas dibujadas y dice cuántas había (prueba interna).
    pub fn forget_rows(&self) -> usize {
        self.forget_headers();
        std::mem::take(&mut *self.imp().rows.borrow_mut()).len()
    }

    /// Avisa (con freno) de que el título, el directorio o los archivos pueden haber cambiado.
    pub(super) fn note_change(&self) {
        if self.imp().changing.replace(true) {
            return;
        }
        let v = self.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            if let Some(v) = v.upgrade() {
                v.imp().changing.set(false);
                v.emit(ViewEvent::Changed)
            }
        });
    }
}
