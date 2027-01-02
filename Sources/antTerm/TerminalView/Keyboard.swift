import AppKit
import TerminalCore

extension TerminalView: NSTextInputClient {
    // MARK: Teclado

    /// Los atajos de las tarjetas solo lo son donde las hay: en la vista clásica o con vim, la tecla es del programa.
    private func shortcut(_ e: NSEvent) -> String? {
        guard let a = Shortcuts.action(for: e, in: config) else { return nil }
        switch a {
        case "previous_command", "next_command": return session.withTerminal { $0.cardsActive } ? a : nil
        case "previous_error", "next_error": return errorCard == nil ? nil : a
        default: return a
        }
    }
    override func performKeyEquivalent(with e: NSEvent) -> Bool {
        guard e.type == .keyDown, window?.firstResponder === self, let action = shortcut(e) else { return false }
        delegate?.terminal(self, perform: action)
        return true
    }

    private static let specialKeys: [UInt16: Key] = [
        36: .enter, 76: .enter, 48: .tab, 51: .backspace, 53: .escape, 126: .up, 125: .down, 123: .left, 124: .right,
        115: .home, 119: .end, 116: .pageUp, 121: .pageDown, 117: .delete, 114: .insert,
        122: .f(1), 120: .f(2), 99: .f(3), 118: .f(4), 96: .f(5), 97: .f(6), 98: .f(7), 100: .f(8), 101: .f(9), 109: .f(10),
        103: .f(11), 111: .f(12), 105: .f(13), 107: .f(14), 113: .f(15), 106: .f(16), 64: .f(17), 79: .f(18), 80: .f(19), 90: .f(20)]

    func mods(_ f: NSEvent.ModifierFlags) -> KeyMods {
        var m: KeyMods = []
        if f.contains(.shift) { m.insert(.shift) }
        if f.contains(.option) { m.insert(.alt) }
        if f.contains(.control) { m.insert(.ctrl) }
        if f.contains(.command) { m.insert(.cmd) }
        return m
    }
    private func optionIsAlt(_ f: NSEvent.ModifierFlags) -> Bool {
        switch config.optionAsAlt {
        case "true": return true
        case "left": return f.rawValue & 0x20 != 0
        case "right": return f.rawValue & 0x40 != 0
        default: return false
        }
    }
    private func input(_ e: NSEvent, _ action: KeyAction, text: String, mods m: KeyMods) -> KeyInput? {
        if let k = Self.specialKeys[e.keyCode] { return KeyInput(k, m, action: action) }
        guard let base = e.characters(byApplyingModifiers: [])?.unicodeScalars.first else { return text.isEmpty ? nil : KeyInput(.char(0), m, text: text, action: action) }
        return KeyInput(.char(base.value), m, text: text, shifted: e.characters(byApplyingModifiers: .shift)?.unicodeScalars.first?.value, action: action)
    }

    override func keyDown(with e: NSEvent) {
        if hasExited { delegate?.terminalExited(self); return }
        if e.isARepeat, keptKey == e.keyCode { return }
        keptKey = nil
        if let action = shortcut(e) { delegate?.terminal(self, perform: action); return }
        NSCursor.setHiddenUntilMouseMoves(true)
        pointer = nil
        restartBlink()
        let f = e.modifierFlags
        if let now = error, marked.isEmpty, f.isDisjoint(with: [.command, .control, .option, .shift]), [53, 36, 76].contains(e.keyCode) {
            keptKey = e.keyCode
            if e.keyCode == 53 { error = nil; scheduleFrame() } else { openFile(now.file, now.place) }
            return
        }
        if e.keyCode == 53, marked.isEmpty, f.isDisjoint(with: [.command, .control, .option, .shift]), let id = selectedCard {
            selectedCard = nil; scheduleFrame()
            if session.withTerminal({ $0.stepCard(from: id, by: 0) }) != nil { keptKey = e.keyCode; return }
        }
        var m = mods(f)
        let alt = f.contains(.option) && optionIsAlt(f)
        let hadMarked = !marked.isEmpty
        typed = ""
        if hadMarked || !(alt || f.contains(.control) || f.contains(.command)) {
            // Deja que macOS resuelva teclas muertas, acentos e IME.
            inKeyDown = true; interpretKeyEvents([e]); inKeyDown = false
            if !marked.isEmpty || (hadMarked && typed.isEmpty) { scheduleFrame(); return }
            if hadMarked { sendText(typed); return }
        } else if alt { typed = e.characters(byApplyingModifiers: f.intersection(.shift)) ?? "" }
        // ⌥ que compone un carácter (@, #, {…) no se envía además como Alt.
        if !alt, !typed.isEmpty { m.remove(.alt) }
        guard let k = input(e, e.isARepeat ? .repeated : .press, text: typed, mods: m) else { return }
        let out = session.withTerminal { t -> [UInt8] in
            let out = t.encode(k)
            if !out.isEmpty { t.scrollToBottom(); if t.selection != nil { t.selection = nil } }
            return out
        }
        if !out.isEmpty { selectedCard = nil; error = nil }
        session.write(out); scheduleFrame()
    }
    override func keyUp(with e: NSEvent) {
        if keptKey == e.keyCode { keptKey = nil; return }
        guard !hasExited, session.withTerminal({ $0.kittyFlags & 2 != 0 }), let k = input(e, .release, text: "", mods: mods(e.modifierFlags)) else { return }
        session.send(k)
    }
    override func flagsChanged(with e: NSEvent) { updateHover(e) }
    override func doCommand(by selector: Selector) {} // evita el pitido: la tecla se codifica en keyDown

    func sendText(_ s: String) {
        guard !s.isEmpty, !hasExited else { return }
        session.withTerminal { $0.scrollToBottom() }
        selectedCard = nil; error = nil
        session.write(s); scheduleFrame()
    }

    // MARK: NSTextInputClient

    private func plain(_ s: Any) -> String { (s as? NSAttributedString)?.string ?? s as? String ?? "" }
    func insertText(_ string: Any, replacementRange: NSRange) {
        marked = ""
        if inKeyDown { typed += plain(string) } else { sendText(plain(string)) } // emoji, dictado…
    }
    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        marked = plain(string)
        // Solo se ve al final, donde se escribe.
        if !marked.isEmpty { selectedCard = nil; error = nil; session.withTerminal { $0.scrollToBottom() } }
        scheduleFrame()
    }
    func unmarkText() { marked = ""; scheduleFrame() }
    func selectedRange() -> NSRange { NSRange(location: 0, length: 0) }
    func markedRange() -> NSRange { marked.isEmpty ? NSRange(location: NSNotFound, length: 0) : NSRange(location: 0, length: marked.utf16.count) }
    func hasMarkedText() -> Bool { !marked.isEmpty }
    func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? { nil }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    func characterIndex(for point: NSPoint) -> Int { 0 }
    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        // Si se está leyendo el historial, donde quedará al volver abajo.
        let (x, y) = session.withTerminal { $0.layout().cursor ?? $0.cursorAtEnd }
        let r = NSRect(x: config.paddingX + CGFloat(x * renderer.font.cellW) / scale, y: config.paddingY + CGFloat(y) / scale,
                       width: CGFloat(renderer.font.cellW) / scale, height: CGFloat(renderer.font.cellH) / scale)
        return window?.convertToScreen(convert(r, to: nil)) ?? r
    }
}
