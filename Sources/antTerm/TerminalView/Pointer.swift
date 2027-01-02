import AppKit
import TerminalCore

extension TerminalView {
    // MARK: Ratón

    /// Columna dibujada y píxeles desde la esquina de la rejilla; puede quedar fuera de ella.
    func place(_ p: NSPoint) -> (col: Int, x: Int, y: Int) {
        let x = Int(p.x * scale) - padPx.x
        return (x / renderer.font.cellW, x, Int((p.y * scale).rounded(.down)) - padPx.y)
    }
    func place(_ e: NSEvent) -> (col: Int, x: Int, y: Int) { place(convert(e.locationInWindow, from: nil)) }
    func hit(_ e: NSEvent) -> Hit { let p = place(e); return session.withTerminal { $0.hit(col: p.col, y: p.y) } }
    /// Celda más cercana, para seleccionar.
    func point(_ e: NSEvent) -> GridPoint {
        switch hit(e) {
        case .cell(let p), .gap(let p):
            // Un rectángulo sigue al ratón aunque la fila acabe antes, como la del comando.
            guard e.modifierFlags.contains(.option) else { return p }
            let col = place(e).col
            return session.withTerminal { t in
                let from = t.layout().rows.first { $0.line == p.line }?.from ?? 0
                return GridPoint(line: p.line, col: min(max(0, col) + from, t.cols - 1))
            }
        case .header(let card, let col):
            // La primera fila bajo la cabecera o, si no se ve, la última de encima.
            return session.withTerminal { t in
                let l = t.layout(), y = l.frames.first { $0.card == card }?.header ?? 0
                guard let r = l.rows.first(where: { $0.y > y }) ?? l.rows.last else { return GridPoint(line: t.viewTopAbs, col: 0) }
                return GridPoint(line: r.line, col: min(r.from + col, t.cols - 1))
            }
        }
    }
    /// Celda y píxel de la pantalla del programa bajo el ratón. Las filas pueden estar dibujadas en otra altura.
    private func screenPlace(_ e: NSEvent, _ t: Terminal) -> (x: Int, y: Int, px: Int, py: Int) {
        let p = place(e), c = t.screenCell(col: p.col, y: p.y), f = renderer.font, line = t.firstAbsLine + t.scrollbackCount + c.y
        let r = t.layout().rows.first { $0.line == line }
        return (c.x, c.y, p.x + (r?.from ?? 0) * f.cellW, p.y + c.y * f.cellH - (r?.y ?? c.y * f.cellH))
    }
    /// Envía el evento al programa si pidió el ratón. ⇧ lo reserva para seleccionar.
    private func report(_ kind: Terminal.MouseKind, _ button: Int, _ e: NSEvent) -> Bool {
        guard !hasExited, kind == .release ? pressedButton != nil : !e.modifierFlags.contains(.shift) else { return false }
        let report = session.withTerminal { t -> (x: Int, y: Int, bytes: [UInt8])? in
            guard t.modes.mouse != .off, t.atBottom else { return nil }
            let c = screenPlace(e, t)
            return (c.x, c.y, t.encodeMouse(kind, button: button, mods: mods(e.modifierFlags), x: c.x, y: c.y, px: c.px, py: c.py))
        }
        guard let report else { return false }
        if kind == .motion {
            if (report.x, report.y) == lastMouseCell { return true }
            lastMouseCell = (report.x, report.y)
        }
        session.write(report.bytes)
        return true
    }

    override func mouseDown(with e: NSEvent) {
        window?.makeFirstResponder(self)
        if e.modifierFlags.contains(.command), case .cell(let p) = hit(e) {
            let (s, found) = session.withTerminal { ($0.url(at: p), $0.place(at: p)) }, u = s.flatMap { URL(string: $0) }
            if let u, !u.isFileURL { open(u); return }
            // Al pulsar ⌘ ya se miró si existe; si no ha dado tiempo, se abre en cuanto se sepa.
            if let found, found != pointed || !placeKnown || placeFile != nil {
                if found == pointed, let f = placeFile { openFile(f, found) } else {
                    look(found) { [weak self] f in if let f { self?.openFile(f, found) } else if let u { self?.open(u) } }
                }
                return
            }
            if let u { open(u); return }
        }
        let at = convert(e.locationInWindow, from: nil)
        if let b = session.withTerminal({ button(at: at, $0) }), b.card == hoverCard || b.card == selectedCard { pressedCardButton = b; return }
        if report(.press, 0, e) { pressedButton = 0; return }
        selectedCard = nil; error = nil
        let p = point(e)
        selectionUnit = min(3, e.clickCount)
        session.withTerminal { t in
            if e.modifierFlags.contains(.shift), let s = t.selection {
                selectionAnchor = (s.anchor, e.locationInWindow); t.selection = Selection(anchor: s.anchor, head: p); return
            }
            selectionAnchor = (p, e.locationInWindow)
            t.selection = selectionUnit == 2 ? t.wordSelection(at: p) : selectionUnit == 3 ? t.lineSelection(at: p) : nil
        }
        scheduleFrame()
    }
    override func mouseDragged(with e: NSEvent) {
        if pressedCardButton != nil { return }
        if pressedButton != nil { _ = report(.motion, 0, e); return }
        extendSelection(e)
        let y = convert(e.locationInWindow, from: nil).y
        autoscroll?.invalidate(); autoscroll = nil
        if y < 0 || y > bounds.height {
            let t = Timer(timeInterval: 0.04, repeats: true) { [weak self] _ in
                guard let self else { return }
                session.withTerminal { $0.scrollView(by: y < 0 ? 1 : -1) }
                extendSelection(e)
            }
            RunLoop.main.add(t, forMode: .common); autoscroll = t
        }
    }
    private func extendSelection(_ e: NSEvent) {
        guard let (anchor, origin) = selectionAnchor else { return }
        let p = point(e)
        if selectionUnit == 1, p == anchor, abs(e.locationInWindow.x - origin.x) < CGFloat(renderer.font.cellW) / scale / 2 { return }
        session.withTerminal { t in
            if selectionUnit == 1 {
                t.selection = Selection(anchor: anchor, head: p, rectangular: e.modifierFlags.contains(.option))
            } else {
                let a = selectionUnit == 2 ? t.wordSelection(at: anchor) : t.lineSelection(at: anchor)
                let b = selectionUnit == 2 ? t.wordSelection(at: p) : t.lineSelection(at: p)
                t.selection = p < anchor ? Selection(anchor: a.end, head: b.start) : Selection(anchor: a.start, head: b.end)
            }
        }
        scheduleFrame()
    }
    override func mouseUp(with e: NSEvent) {
        autoscroll?.invalidate(); autoscroll = nil
        let selecting = selectionAnchor != nil
        selectionAnchor = nil
        if let b = pressedCardButton {
            pressedCardButton = nil
            let at = convert(e.locationInWindow, from: nil)
            if let now = session.withTerminal({ button(at: at, $0) }), now == b, b.enabled, e.clickCount < 2 { perform(b.action, on: b.card) } // un doble clic no repite dos veces
            followSoon(after: NSEvent.doubleClickInterval) // hasta entonces, el botón tampoco se mueve
            return
        }
        if pressedButton != nil { _ = report(.release, 0, e); pressedButton = nil; return }
        if selecting { session.withTerminal { if $0.selection != nil { $0.keepView() } } }
        followSoon(after: NSEvent.doubleClickInterval) // puede venir otro clic en el mismo sitio
        if config.copyOnSelect, let s = session.withTerminal({ $0.selectedText }) { copy(s) }
    }
    override func rightMouseDown(with e: NSEvent) {
        if report(.press, 2, e) { pressedButton = 2 } else { super.rightMouseDown(with: e) }
    }
    override func rightMouseUp(with e: NSEvent) { if pressedButton == 2 { _ = report(.release, 2, e); pressedButton = nil } else { super.rightMouseUp(with: e) } }
    override func rightMouseDragged(with e: NSEvent) { if pressedButton == 2 { _ = report(.motion, 2, e) } }
    override func otherMouseDown(with e: NSEvent) { if e.buttonNumber == 2, report(.press, 1, e) { pressedButton = 1 } }
    override func otherMouseUp(with e: NSEvent) { if pressedButton == 1 { _ = report(.release, 1, e); pressedButton = nil } }
    override func otherMouseDragged(with e: NSEvent) { if pressedButton == 1 { _ = report(.motion, 1, e) } }
    override func menu(for event: NSEvent) -> NSMenu? { window?.makeFirstResponder(self); let p = convert(event.locationInWindow, from: nil); return AppDelegate.contextMenu(config, card: cardItems(at: p), file: fileItems(at: p)) }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }
    override func mouseMoved(with e: NSEvent) { let p = convert(e.locationInWindow, from: nil); movePointer(p); updateHover(e, at: p); if !e.modifierFlags.contains(.command) { _ = report(.motion, 3, e) } }
    override func mouseExited(with e: NSEvent) { setHover(0); setPlace(nil); movePointer(nil) }
    private func movePointer(_ p: NSPoint?) {
        let old = (hoverCard, hoverButton)
        pointer = p
        session.withTerminal { updateCards($0) }
        updateCursor()
        if old != (hoverCard, hoverButton) { scheduleFrame() }
    }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .iBeam) }
    /// `at`: donde está el ratón, si el evento lo dice; el de una tecla no.
    func updateHover(_ e: NSEvent, at p: NSPoint? = nil) {
        guard e.modifierFlags.contains(.command), let w = window else { setHover(0); setPlace(nil); return }
        let local = p ?? convert(w.mouseLocationOutsideOfEventStream, from: nil)
        guard bounds.contains(local) else { return }
        let at = place(local)
        let (id, isURL, found) = session.withTerminal { t -> (UInt16, Bool, FilePlace?) in
            guard (0..<cols).contains(at.col), at.y < rows * renderer.font.cellH, case .cell(let p) = t.hit(col: at.col, y: at.y),
                  let l = t.line(abs: p.line), p.col < l.cells.count else { return (0, false, nil) }
            let u = t.url(at: p)
            return (l.cells[p.col].link, u != nil, u == nil || u!.hasPrefix("file://") ? t.place(at: p) : nil)
        }
        setHover(id); setPlace(found); (isURL || placeFile != nil ? NSCursor.pointingHand : .iBeam).set()
    }
    private func setHover(_ id: UInt16) { if id != hoverLink { hoverLink = id; scheduleFrame() } }

    override func scrollWheel(with e: NSEvent) {
        let precise = e.hasPreciseScrollingDeltas
        scrollEnd?.invalidate(); scrollEnd = nil
        defer { if precise { followAfterTouch(e) } }
        let bytes = session.withTerminal { t -> [UInt8]? in // nil: aún no llega a moverse
            let reports = t.modes.mouse != .off && t.modes.mouse != .x10 && !e.modifierFlags.contains(.shift) && t.atBottom
            if precise, !reports, !t.isAlt {
                let n = Self.whole(&scrollPixels, e.scrollingDeltaY * scale)
                guard n != 0 else { return nil }
                t.scroll(px: n)
                return []
            }
            let n = Self.whole(&scrollLines, precise ? e.scrollingDeltaY * scale / CGFloat(renderer.font.cellH) : e.scrollingDeltaY * 3)
            guard n != 0 else { return nil }
            if reports {
                let c = screenPlace(e, t)
                let one = t.encodeMouse(.press, button: n > 0 ? 64 : 65, mods: mods(e.modifierFlags), x: c.x, y: c.y, px: c.px, py: c.py)
                return Array(repeatElement(one, count: min(abs(n), 20)).joined())
            }
            if t.isAlt {
                guard t.modes.altScroll else { return [] }
                let one = t.encode(KeyInput(n > 0 ? .up : .down))
                return Array(repeatElement(one, count: min(abs(n), 50)).joined())
            }
            t.scrollView(by: n)
            return []
        }
        guard let bytes else { return }
        session.write(bytes); scheduleFrame()
    }
    /// Un roce del trackpad no puede dejar la vista a unos píxeles del final, sin cursor y sin seguir la salida.
    private func followAfterTouch(_ e: NSEvent) {
        let done = !e.phase.isDisjoint(with: [.ended, .cancelled]), momentumDone = !e.momentumPhase.isDisjoint(with: [.ended, .cancelled])
        // Algunos ratones mandan píxeles sin fases: no avisan de que terminan.
        guard done || momentumDone || (e.phase.isEmpty && e.momentumPhase.isEmpty) else { return }
        if momentumDone { followIfClose(); return }
        // Tras el gesto puede venir la inercia, o el siguiente paso de un ratón sin fases: volver ya daría un salto.
        followSoon()
    }
    private func followSoon(after wait: TimeInterval = 0.2) {
        scrollEnd?.invalidate()
        let t = Timer(timeInterval: wait, repeats: false) { [weak self] _ in self?.followIfClose() }
        RunLoop.main.add(t, forMode: .common); scrollEnd = t
    }
    private func followIfClose() {
        // Con el botón pulsado, la vista no se mueve bajo el puntero: se vuelve a mirar al soltarlo.
        if selectionAnchor != nil || pressedCardButton != nil { return }
        let follow = session.withTerminal { t in
            guard !t.atBottom, t.shouldFollow else { return false }
            t.scrollToBottom()
            return true
        }
        if follow { scrollPixels = 0; scheduleFrame() }
    }
    /// Suma un movimiento y devuelve su parte entera; el resto queda para el siguiente.
    private static func whole(_ rest: inout CGFloat, _ delta: CGFloat) -> Int {
        rest += delta
        let n = Int(rest)
        rest -= CGFloat(n)
        return n
    }
}
