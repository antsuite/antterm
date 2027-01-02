import AppKit
import TerminalCore

extension TerminalView {
    // MARK: Tarjetas

    /// Pone al día la tarjeta seleccionada y la que está bajo el ratón: pueden irse, o moverse sin que se mueva él.
    func updateCards(_ t: Terminal) {
        if let id = selectedCard, t.stepCard(from: id, by: 0) == nil { selectedCard = nil }
        if let e = error, t.stepCard(from: e.card, by: 0) == nil || Self.text(t, e.place) != e.text { error = nil }
        hoverCard = pointer.flatMap { card(at: $0, t) }
        hoverButton = pointer.flatMap { button(at: $0, t) }.flatMap { $0.enabled ? $0.action : nil }
    }
    /// Tarjeta con cabecera en un punto de la vista, contando su marco.
    func card(at p: NSPoint, _ t: Terminal) -> UInt32? {
        let y = place(p).y, reach = Int(CardLook.reach * scale)
        return t.layout().frames.first { $0.state != .writing && ($0.top - reach..<$0.bottom + reach).contains(y) }?.card
    }
    /// Al desplazarse o llegar texto, un botón puede irse de debajo del ratón sin que este se mueva.
    func updateCursor() {
        guard hasHandCursor != (hoverButton != nil) else { return }
        hasHandCursor.toggle()
        (hasHandCursor ? NSCursor.pointingHand : .iBeam).set()
    }
    /// Botón que se ve en un punto, aunque no se pueda usar: solo los tienen la tarjeta seleccionada y la que está bajo el ratón.
    func button(at p: NSPoint, _ t: Terminal) -> CardButton? {
        let at = place(p)
        guard (0..<cols * renderer.font.cellW).contains(at.x), (0..<rows * renderer.font.cellH).contains(at.y), case .header(let id, let col) = t.hit(col: at.col, y: at.y),
              let b = t.cardHeader(id, buttons: true)?.buttons.first(where: { ($0.from..<$0.to).contains(col) }) else { return nil }
        return (id, b.action, b.enabled)
    }
    func selectCard(by delta: Int) {
        error = nil
        session.withTerminal { t in
            let next = t.stepCard(from: selectedCard, by: delta)
            if let next { t.selection = nil; t.revealCard(next) } else if selectedCard != nil { t.scrollToBottom() }
            selectedCard = next
        }
    }
    func perform(_ action: CardAction, on id: UInt32) {
        guard action == .repeat else {
            if let s = session.withTerminal({ $0.cardText(id, action) }) { copy(s) } else { NSSound.beep() }
            return
        }
        // Comprobar y preparar el texto con el mismo cerrojo: si el programa cambia de modo entre medias, un salto de línea ejecutaría.
        let bytes = session.withTerminal { t -> [UInt8]? in
            guard !hasExited, t.canRepeat(id), let s = t.cardText(id, .repeat) else { return nil }
            t.scrollToBottom(); t.selection = nil
            return t.encodePaste(s)
        }
        guard let bytes else { NSSound.beep(); return }
        selectedCard = nil
        session.write(bytes); scheduleFrame()
    }
    /// Lanza la tarea si el prompt está vacío.
    func launch(_ t: ProjectTask) -> Bool {
        guard !hasExited, session.runHere(t) else { return false }
        selectedCard = nil; scheduleFrame()
        return true
    }
    @objc private func cardMenuAction(_ i: NSMenuItem) {
        if let id = i.representedObject as? UInt32, let a = CardAction(rawValue: UInt8(i.tag)) { perform(a, on: id) }
    }
    func cardItems(at p: NSPoint) -> [NSMenuItem] {
        session.withTerminal { t in
            guard let id = card(at: p, t) else { return [] }
            let cut = t.layout().frames.first { $0.card == id }?.incomplete == true
            func reason(_ a: CardAction) -> String {
                if a == .copyOutput || a == .copyAll { return cut ? tr("terminal.output_cut") : tr("terminal.no_output") }
                guard let s = t.cardText(id, .copyCommand) else { return tr("terminal.unknown_command") }
                return a == .repeat && s.contains(where: \.isNewline) && !t.modes.bracketedPaste ? tr("terminal.runs_each_line") : tr("terminal.needs_prompt")
            }
            return [(tr("cards.copy_command"), CardAction.copyCommand), (tr("cards.copy_output"), .copyOutput), (tr("terminal.copy_all"), .copyAll), (tr("cards.repeat"), .repeat)].map { title, action in
                let ok = action == .repeat ? t.canRepeat(id) : t.cardText(id, action) != nil
                // Sin acción, el menú lo desactiva.
                let i = NSMenuItem(title: title, action: ok ? #selector(cardMenuAction(_:)) : nil, keyEquivalent: "")
                i.target = self; i.tag = Int(action.rawValue); i.representedObject = id
                if !ok { i.toolTip = reason(action) }
                return i
            }
        }
    }
}
