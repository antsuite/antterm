import AppKit
import SwiftUI
import TerminalCore

/// Lo que enseña la ventana del histórico. Lee y busca en segundo plano.
final class HistoryModel: ObservableObject {
    struct Row: Identifiable, Equatable {
        let id: String, title: String, detail: String, time: String, color: TabColor?, pinned: Bool
        /// La línea donde apareció lo buscado.
        let found: String?
    }
    struct Day: Identifiable, Equatable { let label: String; var rows: [Row]; var id: String { label } }
    struct Pane: Identifiable { let id: Int; let directory: String; let text: AttributedString }

    @Published var query = "" { didSet { if query != oldValue { opensWhenFound = false; reload(delay: 0.15) } } }
    @Published private(set) var days: [Day] = []
    @Published var selected: String? { didSet { if selected != oldValue { loadPreview() } } }
    @Published private(set) var preview: [Pane] = []
    @Published private(set) var isSearching = false
    @Published private(set) var isEmpty = false
    /// Se pulsó Intro antes de que acabara la búsqueda.
    var opensWhenFound = false
    let recorder: Recorder
    private let queue = DispatchQueue(label: "dev.antterm.history.read", qos: .userInitiated)
    /// Cambia con cada búsqueda y cada vista previa: lo que llega de una anterior se descarta.
    private var search = Ticket(), look = Ticket()
    private final class Ticket: @unchecked Sendable {
        private let lock = NSLock(); private var cancelled = false
        var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }
        func cancel() { lock.lock(); cancelled = true; lock.unlock() }
    }

    init(recorder: Recorder) { self.recorder = recorder }

    var config: Config { AppDelegate.shared.config }
    var theme: Theme { config.theme(dark: NSApp.isDark) }

    /// `delay`: espera a que se deje de escribir.
    func reload(delay: Double = 0) {
        guard let store = recorder.store else { return }
        search.cancel(); let ticket = Ticket(); search = ticket
        isSearching = true
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        queue.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard !ticket.isCancelled else { return }
            let all = store.closed()
            var days: [Day] = [], shown = Date()
            func publish(done: Bool) {
                let copy = days
                DispatchQueue.main.async { if let self, !ticket.isCancelled { self.show(copy, empty: all.isEmpty, done: done) } }
            }
            for e in all.sorted(by: { ($0.closed ?? 0) > ($1.closed ?? 0) }) {
                if ticket.isCancelled { return }
                let found = q.isEmpty ? nil : store.find(e.id, q)
                if !q.isEmpty, found == nil { continue }
                let label = HistoryDate.day(e.closed ?? e.updated), row = Self.row(e, found)
                if days.last?.label == label { days[days.count - 1].rows.append(row) } else { days.append(Day(label: label, rows: [row])) }
                if !q.isEmpty, Date().timeIntervalSince(shown) > 0.2 { shown = Date(); publish(done: false) }
            }
            publish(done: true)
        }
    }
    private static func row(_ e: HistoryEntry, _ found: String?) -> Row {
        let folder = e.panes.first?.directory.map { ($0 as NSString).abbreviatingWithTildeInPath }
        let title = e.name ?? folder ?? e.title
        let extra = [e.name == nil ? nil : folder, e.panes.lazy.compactMap(\.command).first, e.panes.count > 1 ? tr("history.panes", ["n": e.panes.count]) : nil].compactMap { $0 }
        return Row(id: e.id, title: title, detail: extra.joined(separator: " · "), time: HistoryDate.time(e.closed ?? e.updated), color: e.color, pinned: e.pinned,
                   found: found.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) })
    }
    private func show(_ new: [Day], empty: Bool, done: Bool) {
        let old = days.flatMap(\.rows).map(\.id), now = new.flatMap(\.rows).map(\.id)
        if days != new { days = new }
        isEmpty = empty; isSearching = !done
        // Si la elegida se fue, la que ocupa su sitio.
        if selected == nil || !now.contains(selected!) {
            let at = selected.flatMap { old.firstIndex(of: $0) } ?? 0
            selected = now.isEmpty ? nil : now[min(at, now.count - 1)]
        }
        if done, opensWhenFound { opensWhenFound = false; reopen() }
    }
    private func loadPreview() {
        look.cancel(); let ticket = Ticket(); look = ticket
        guard let id = selected, let store = recorder.store else { preview = []; return }
        let colors = theme.colors, font = FontSet.resolve(config.fontFamily, 12) as NSFont? ?? .monospacedSystemFont(ofSize: 12, weight: .regular)
        queue.async { [weak self] in
            guard !ticket.isCancelled, let e = store.get(id) else { return }
            let panes = e.panes.enumerated().map { i, p in
                Pane(id: i, directory: p.directory ?? "", text: Self.styled(HistoryRun.runs(store.text(id, i) ?? "", colors: colors, lastLines: 2000), font))
            }
            DispatchQueue.main.async { if !ticket.isCancelled { self?.preview = panes } }
        }
    }
    private static func styled(_ runs: [HistoryRun], _ font: NSFont) -> AttributedString {
        var out = AttributedString()
        let bold = Font(NSFontManager.shared.convert(font, toHaveTrait: .boldFontMask)), regular = Font(font)
        for r in runs {
            var s = AttributedString(r.text)
            let f = CellFlags(rawValue: r.flags), c = Color(nsColor: NSColor(rgb: r.fg))
            s.swiftUI.font = f.contains(.bold) ? bold : regular
            s.swiftUI.foregroundColor = f.contains(.invisible) ? .clear : f.contains(.faint) ? c.opacity(0.6) : c
            if let b = r.bg { s.swiftUI.backgroundColor = Color(nsColor: NSColor(rgb: b)) }
            out += s
        }
        return out
    }

    /// Intro abre lo que se busca, no lo que quedara elegido de antes.
    func enter() { if isSearching { opensWhenFound = true } else { reopen() } }
    func reopen() {
        guard let id = selected else { return }
        guard let e = recorder.store?.reopenable(id) else { NSSound.beep(); reload(); return }
        AppDelegate.shared.reopen([e], in: AppDelegate.shared.history?.target)
    }
    func delete() { if let selected { recorder.delete(selected) } }
    func move(_ d: Int) {
        let ids = days.flatMap(\.rows).map(\.id)
        guard !ids.isEmpty else { return }
        let at = selected.flatMap { ids.firstIndex(of: $0) } ?? 0
        selected = ids[min(max(at + d, 0), ids.count - 1)]
    }
}

final class HistoryWindowController: NSWindowController, NSWindowDelegate {
    let model: HistoryModel

    init(recorder: Recorder) {
        model = HistoryModel(recorder: recorder)
        let w = HistoryPanel(contentRect: NSRect(x: 0, y: 0, width: 860, height: 540), styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        super.init(window: w)
        w.title = tr("history.title"); w.isReleasedWhenClosed = false; w.isRestorable = false; w.tabbingMode = .disallowed
        w.contentMinSize = NSSize(width: 560, height: 320)
        w.delegate = self; w.model = model
        let host = NSHostingView(rootView: HistoryView(m: model, clear: { [weak self] in self?.askClear() }))
        host.sizingOptions = []; w.contentView = host
        w.setContentSize(NSSize(width: 860, height: 540))
        recorder.onChange = { [weak self] in if self?.window?.isVisible == true { self?.model.reload() } }
    }
    required init?(coder: NSCoder) { fatalError() }

    /// La ventana desde la que se pidió: ahí se reabre.
    private weak var origin: TerminalWindowController?
    func show(over c: TerminalWindowController?) {
        if window?.isVisible != true { window?.center(); model.query = ""; model.selected = nil }
        origin = c ?? origin
        model.reload()
        window?.makeKeyAndOrderFront(nil)
    }
    var target: TerminalWindowController? { origin.flatMap { o in AppDelegate.shared.windows.contains { $0 === o } ? o : nil } }

    func windowWillClose(_ n: Notification) { model.opensWhenFound = false }

    func askClear() {
        guard let w = window, w.attachedSheet == nil else { return }
        let a = NSAlert()
        a.alertStyle = .warning
        a.messageText = tr("history.clear_title"); a.informativeText = tr("history.clear_text")
        a.addButton(withTitle: tr("history.clear")).hasDestructiveAction = true
        a.addButton(withTitle: tr("common.cancel"))
        a.beginSheetModal(for: w) { [weak self] in if $0 == .alertFirstButtonReturn { self?.model.recorder.clear() } }
    }
}

/// Las flechas e Intro funcionan también mientras se escribe en el buscador.
private final class HistoryPanel: NSWindow {
    weak var model: HistoryModel?
    override func sendEvent(_ e: NSEvent) {
        if e.type == .keyDown, attachedSheet == nil, let model {
            let mods = e.modifierFlags.intersection([.command, .shift, .option, .control])
            let composing = (firstResponder as? NSTextView)?.hasMarkedText() == true
            let onButton = firstResponder != nil && !(firstResponder is NSTextView) && firstResponder !== self && firstResponder is NSControl
            // Escribiendo, ⌘⌫ borra el texto.
            let writing = (firstResponder as? NSTextView).map { $0.isFieldEditor && !$0.string.isEmpty } ?? false
            if !composing, !onButton {
                switch (e.keyCode, mods) {
                case (125, []): model.move(1); return
                case (126, []): model.move(-1); return
                case (36, []), (76, []): model.enter(); return
                case (51, .command) where !writing: model.delete(); return
                default: break
                }
            }
        }
        super.sendEvent(e)
    }
    override func cancelOperation(_ s: Any?) { if let model, !model.query.isEmpty { model.query = "" } else { close() } }
}

struct HistoryView: View {
    @ObservedObject var m: HistoryModel
    let clear: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField(tr("history.search_hint"), text: $m.query).textFieldStyle(.plain).accessibilityLabel(tr("history.search"))
                if m.isSearching, !m.query.isEmpty { ProgressView().controlSize(.small).accessibilityLabel(tr("history.searching")) }
            }.padding(.horizontal, 12).frame(height: 38)
            Divider()
            if m.days.isEmpty {
                Text(m.isEmpty ? tr("history.empty") : m.isSearching ? tr("common.searching") : tr("common.nothing_matches"))
                    .foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HStack(spacing: 0) {
                    list.frame(width: 290)
                    Divider()
                    preview
                }
            }
            Divider()
            HStack {
                Button(tr("history.clear_menu"), action: clear).disabled(m.isEmpty)
                Spacer()
                Button(tr("history.delete")) { m.delete() }.disabled(m.selected == nil).help("⌘⌫")
                Button(tr("history.reopen")) { m.reopen() }.disabled(m.selected == nil).buttonStyle(.borderedProminent)
            }.padding(10)
        }
        .font(.system(size: 13))
        .background(Color(nsColor: .windowBackgroundColor))
    }

    private var list: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 1) {
                    ForEach(m.days) { d in
                        Text(d.label.prefix(1).uppercased() + d.label.dropFirst()).font(.system(size: 11, weight: .semibold)).foregroundStyle(.secondary)
                            .padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 3).accessibilityAddTraits(.isHeader)
                        ForEach(d.rows) { row($0).id($0.id) }
                    }
                }.padding(6)
            }
            .onChange(of: m.selected) { id in if let id { proxy.scrollTo(id) } }
        }
    }
    private func row(_ r: HistoryModel.Row) -> some View {
        let on = m.selected == r.id, theme = m.theme
        return HStack(alignment: .top, spacing: 8) {
            RoundedRectangle(cornerRadius: 1.5).fill(r.color.map { Color(nsColor: NSColor(rgb: theme.color($0))) } ?? .clear).frame(width: 3).padding(.vertical, 2)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 4) {
                    if r.pinned { Image(systemName: "pin.fill").font(.system(size: 9)).foregroundStyle(.secondary).accessibilityLabel(tr("history.pinned")) }
                    Text(r.title).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 6)
                    Text(r.time).font(.system(size: 11)).monospacedDigit().foregroundStyle(.secondary)
                }
                if !r.detail.isEmpty { Text(r.detail).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1) }
                if let f = r.found, f != r.title { Text(f).font(.system(size: 11, design: .monospaced)).lineLimit(1) }
            }
        }
        .padding(.horizontal, 7).padding(.vertical, 5)
        .fixedSize(horizontal: false, vertical: true)
        .background(RoundedRectangle(cornerRadius: 6).fill(on ? Color.accentColor.opacity(0.25) : .clear))
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { m.selected = r.id; m.reopen() }
        .simultaneousGesture(TapGesture().onEnded { m.selected = r.id })
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { m.selected = r.id }
        .accessibilityAction(named: tr("history.reopen")) { m.selected = r.id; m.reopen() }
    }
    private var preview: some View {
        GeometryReader { g in
            ScrollView([.vertical, .horizontal]) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(m.preview) { p in
                        if m.preview.count > 1 {
                            Text((p.directory as NSString).abbreviatingWithTildeInPath).font(.system(size: 11, weight: .semibold)).foregroundStyle(Color(nsColor: NSColor(rgb: m.theme.colors.foreground)).opacity(0.6))
                                .padding(.top, p.id == 0 ? 0 : 14).padding(.bottom, 4)
                        }
                        Text(p.text).textSelection(.enabled).fixedSize()
                    }
                }.padding(10).frame(minWidth: g.size.width, minHeight: g.size.height, alignment: .topLeading) // lo corto, arriba
            }
            .defaultScrollAnchor(.bottomLeading)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Color(nsColor: NSColor(rgb: m.theme.colors.background)))
        .accessibilityLabel(tr("history.preview"))
    }
}
