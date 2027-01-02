import AppKit
import TerminalCore

final class TerminalSearch {
    var bar: NSView?, field: NSSearchField?, label: NSTextField?
    var current: SearchMatch?
    private var refresh: Timer?

    func cancelRefresh() { refresh?.invalidate(); refresh = nil }
    func resized(_ view: TerminalView) {
        current = nil
        refreshSoon(view)
    }

    /// Agrupa ráfagas de salida sin desplazar al usuario mientras lee.
    func refreshSoon(_ view: TerminalView) {
        guard field?.stringValue.isEmpty == false, refresh == nil else { return }
        refresh = Timer.scheduledTimer(withTimeInterval: 0.15, repeats: false) { [weak view] _ in
            view?.navigate(0, reveal: false)
        }
    }
}

extension TerminalView: NSSearchFieldDelegate {
    func startSearch() {
        if searchUI.bar == nil {
            let bar = NSVisualEffectView(frame: NSRect(x: max(8, bounds.width - 328), y: 8, width: min(320, bounds.width - 16), height: 36))
            bar.material = .popover; bar.blendingMode = .withinWindow; bar.wantsLayer = true; bar.layer?.cornerRadius = 8
            bar.autoresizingMask = [.minXMargin, .maxYMargin]
            let field = NSSearchField(frame: NSRect(x: 8, y: 6, width: bar.bounds.width - 88, height: 24))
            field.placeholderString = tr("terminal.find"); field.delegate = self; field.autoresizingMask = .width
            field.setAccessibilityLabel(tr("terminal.find_label"))
            let label = NSTextField(labelWithString: "")
            label.frame = NSRect(x: bar.bounds.width - 76, y: 10, width: 68, height: 16)
            label.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular); label.alignment = .right; label.textColor = .secondaryLabelColor
            bar.addSubview(field); bar.addSubview(label); addSubview(bar)
            searchUI.bar = bar; searchUI.field = field; searchUI.label = label
        }
        window?.makeFirstResponder(searchUI.field)
    }
    func endSearch() {
        guard searchUI.bar != nil else { return }
        searchUI.bar?.removeFromSuperview(); searchUI.bar = nil; searchUI.field = nil; searchUI.label = nil
        searchUI.cancelRefresh()
        searchUI.current = nil
        session.withTerminal { _ = $0.findMatch("") }
        window?.makeFirstResponder(self); scheduleFrame()
    }

    func controlTextDidChange(_ n: Notification) { navigate(0) }

    func navigate(_ direction: Int, reveal: Bool = true) {
        guard let field = searchUI.field else { return }
        let query = field.stringValue
        searchUI.cancelRefresh()
        let result = session.withTerminal { terminal in
            let status = terminal.findMatch(query, direction: direction)
            if reveal, let m = status.current { terminal.reveal(abs: m.start.line) }
            return status
        }
        searchUI.current = result.current
        searchUI.label?.stringValue = result.count == 0 ? (query.isEmpty ? "" : "0") : "\(result.number)/\(result.count)"
        scheduleFrame()
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        switch sel {
        case #selector(NSResponder.insertNewline(_:)): navigate(NSEvent.modifierFlags.contains(.shift) ? 1 : -1)
        case #selector(NSResponder.cancelOperation(_:)): endSearch()
        default: return false
        }
        return true
    }
}
