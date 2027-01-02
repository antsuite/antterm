import AppKit
import TerminalCore

extension TerminalView {
    // MARK: Portapapeles y arrastre

    func copy(_ s: String) { Self.pasteboard.clearContents(); Self.pasteboard.setString(s, forType: .string) }
    /// El texto seleccionado o, si no hay, la salida de la tarjeta seleccionada.
    func copySelection() {
        if let s = session.withTerminal({ $0.selectedText }) { copy(s) } else if let id = selectedCard { perform(.copyOutput, on: id) }
    }
    func pasteClipboard() {
        let pb = Self.pasteboard
        if let urls = pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL], !urls.isEmpty {
            paste(urls.map { Self.quote($0.path) }.joined(separator: " "))
        } else if let s = pb.string(forType: .string) { paste(s) }
    }
    static func quote(_ p: String) -> String {
        p.allSatisfy { $0.isLetter || $0.isNumber || "/._-+@%".contains($0) } ? p : "'" + p.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
    private func paste(_ s: String) {
        guard !s.isEmpty, !hasExited else { return }
        let go = { [self] in selectedCard = nil; error = nil; session.withTerminal { $0.scrollToBottom() }; session.paste(s); scheduleFrame() }
        let risky = config.pasteProtection && s.contains(where: \.isNewline) && !session.withTerminal { $0.modes.bracketedPaste }
        guard risky, let window else { go(); return }
        let a = NSAlert()
        a.messageText = tr("terminal.paste_title")
        a.informativeText = tr("terminal.paste_text") + "\n\n" + s.prefix(300)
        a.addButton(withTitle: tr("menu.paste")); a.addButton(withTitle: tr("common.cancel"))
        a.beginSheetModal(for: window) { if $0 == .alertFirstButtonReturn { go() } }
    }
    override func draggingEntered(_ s: NSDraggingInfo) -> NSDragOperation { .copy }
    override func performDragOperation(_ s: NSDraggingInfo) -> Bool {
        let pb = s.draggingPasteboard
        if let urls = pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL], !urls.isEmpty {
            paste(urls.map { Self.quote($0.path) }.joined(separator: " ") + " ")
        } else if let t = pb.string(forType: .string) { paste(t) } else { return false }
        window?.makeFirstResponder(self)
        return true
    }
}
