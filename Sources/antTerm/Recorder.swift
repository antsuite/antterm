import AppKit
import TerminalCore

/// Guarda las pestañas en el histórico: un rato después de cada cambio y al cerrarlas. Solo se usa desde el hilo principal.
final class Recorder {
    /// Lo que ya está en disco de un panel, por su posición en la pestaña.
    struct Written { let pane: ObjectIdentifier; let changes: UInt64 }

    /// nil: no hay nada que ver ni donde guardar.
    private(set) var store: HistoryStore?
    private(set) var isOn = false
    private var config = Config()
    /// En orden: lo que se encola antes, se escribe antes.
    private let queue = DispatchQueue(label: "dev.antterm.history", qos: .utility)
    private var warned = false
    private let warn: (String) -> Void
    /// Segundos entre guardados según lo que ocupa la pestaña. Las pruebas lo acortan.
    var wait = HistoryStore.wait(bytes:)
    /// Guardados hechos, para las pruebas.
    private(set) var saves = 0

    init(warn: @escaping (String) -> Void) { self.warn = warn }

    /// Al arrancar y al recargar la configuración. Sin guardar, el histórico que hubiera se sigue pudiendo ver.
    func apply(_ c: Config, tabs: [TerminalTab]) {
        config = c; isOn = c.tabHistory
        if store == nil, isOn || HistoryStore.exists {
            do { store = try HistoryStore(); heartbeat() } catch { failed("\(error)") }
        }
        if isOn { tabs.forEach(changed) } else { tabs.forEach(forget) }
        prune(after: 5) // antes, que vuelvan las fijadas y se ofrezcan las de la última vez
    }
    /// Tras un cuelgue, así se sabe cuándo se cerró lo que había.
    private func heartbeat() {
        let t = Timer(timeInterval: 300, repeats: true) { [weak self] _ in
            guard let self, let store = self.store else { return }
            self.queue.async { store.touch() }
        }
        t.tolerance = 60; RunLoop.main.add(t, forMode: .common)
    }
    /// Deja de guardar una pestaña abierta y borra lo que hubiera de ella.
    private func forget(_ t: TerminalTab) {
        t.saveTimer?.invalidate(); t.saveTimer = nil
        guard let id = t.historyID, let store else { return }
        t.historyID = nil; t.written = []
        queue.sync { _ = store.delete(id) }
    }
    private func failed(_ e: String) { if !warned { warned = true; warn(e) } }
    /// Avisa de que cambió lo que hay en el histórico.
    var onChange: (() -> Void)?
    private func prune(after: Double = 0) {
        guard let store else { return }
        let days = config.tabHistoryDays, size = config.tabHistorySize
        queue.asyncAfter(deadline: .now() + after) { store.prune(days: days, megabytes: size); DispatchQueue.main.async { [weak self] in self?.onChange?() } }
    }

    // MARK: Guardar

    private func isWorthSaving(_ t: TerminalTab) -> Bool { t.historyID != nil || t.panes.contains { $0.session.used } }
    /// Programa el guardado. Uno a la vez: lo que cambie mientras tanto entra en él.
    func changed(_ t: TerminalTab) {
        guard isOn, store != nil, t.saveTimer == nil, isWorthSaving(t) else { return }
        let due = max(wait(0), wait(t.savedBytes) - Date().timeIntervalSince(t.savedAt))
        let timer = Timer(timeInterval: due, repeats: false) { [weak self, weak t] _ in
            if let self, let t { t.saveTimer = nil; self.save(t) }
        }
        RunLoop.main.add(timer, forMode: .common); t.saveTimer = timer
    }
    /// Tras borrar la pantalla: lo borrado sale del disco ya.
    func flush(_ t: TerminalTab) { if t.historyID != nil { save(t, clearing: true) } }
    private func save(_ t: TerminalTab, clearing: Bool = false) {
        guard isOn, let store, isWorthSaving(t) else { return }
        let isNew = t.historyID == nil
        let (e, texts) = capture(t, store)
        var old = t.lastEntry; old?.updated = e.updated
        guard texts.contains(where: { $0 != nil }) || old != e else { return }
        t.lastEntry = e; saves += 1
        queue.async { [weak self, weak t] in
            guard let error = store.save(e, texts) else { return }
            // Lo borrado no se queda aunque no se pueda escribir lo nuevo.
            if clearing { _ = store.delete(e.id) }
            DispatchQueue.main.async { if let self { self.failed(error); if let t { self.retry(t) } } }
        }
        if isNew, t.pinned { AppDelegate.shared.tabsChanged() } // la fijada recuerda su entrada
    }
    /// Lo que no llegó al disco no cuenta como guardado: se repite entero.
    private func retry(_ t: TerminalTab) {
        t.written = []; t.lastEntry = nil
        if AppDelegate.shared.tabs.contains(where: { $0 === t }) { changed(t) }
    }
    /// La pestaña como entrada, y el texto de los paneles que cambiaron desde el último guardado.
    private func capture(_ t: TerminalTab, _ store: HistoryStore) -> (HistoryEntry, [String?]) {
        let id = t.historyID ?? store.newID()
        t.historyID = id
        var texts: [String?] = [], now: [Written] = [], bytes = 0
        for (i, v) in t.panes.enumerated() {
            let pane = ObjectIdentifier(v), old = t.written.indices.contains(i) && t.written[i].pane == pane ? t.written[i] : nil
            // Lo reabierto que no se ha usado sigue como estaba: guardarlo solo añadiría otra nota y otro prompt.
            let (text, changes) = v.session.withTerminal { s -> (String?, UInt64) in
                old != nil && (old!.changes == s.changes || !v.hasNews) ? (nil, old!.changes) : (s.snapshot(), s.changes)
            }
            texts.append(text); bytes += text?.utf8.count ?? 0
            now.append(Written(pane: pane, changes: changes))
        }
        t.written = now; t.savedAt = Date()
        if bytes > 0 { t.savedBytes = bytes }
        let e = HistoryEntry(id: id, title: t.automaticTitle, name: t.name, color: t.color, pinned: t.pinned, tabGroup: t.group, layout: t.layout, panes: t.panes.map(\.saved),
                             updated: HistoryDate.now, closed: nil, group: "", order: 0, byApp: false)
        return (e, texts)
    }

    // MARK: Cerrar

    /// Lo que se cierra a la vez, antes de terminar sus shells. Vuelve cuando está escrito.
    func close(_ tabs: [TerminalTab], byApp: Bool = false) {
        tabs.forEach { $0.saveTimer?.invalidate(); $0.saveTimer = nil }
        guard isOn, let store else { return }
        let group = store.newID()
        let all = tabs.filter(isWorthSaving).enumerated().map { i, t in
            var (e, texts) = capture(t, store)
            e.closed = e.updated; e.group = group; e.order = i; e.byApp = byApp
            return (e, texts)
        }
        write(all, store)
    }
    /// Un panel de una división cerrado aparte queda como pestaña propia.
    func closePane(_ v: TerminalView, of t: TerminalTab) {
        guard isOn, let store, v.session.used || v.restored else { return }
        let now = HistoryDate.now
        let e = HistoryEntry(id: store.newID(), title: v.title, name: nil, color: t.color, pinned: false, tabGroup: t.group, layout: .one(0), panes: [v.saved],
                             updated: now, closed: now, group: store.newID(), order: 0, byApp: false)
        write([(e, [v.session.withTerminal { $0.snapshot() }])], store)
    }
    private func write(_ all: [(HistoryEntry, [String?])], _ store: HistoryStore) {
        guard !all.isEmpty else { return }
        if let e = queue.sync(execute: { all.compactMap { store.save($0.0, $0.1) }.first }) { failed(e) }
        prune()
    }

    // MARK: Reabrir

    /// La entrada pasa a ser la de esta pestaña y sale del histórico.
    func adopt(_ t: TerminalTab, _ e: HistoryEntry) {
        guard let store else { return }
        guard isOn else { _ = queue.sync { store.delete(e.id) }; return }
        t.historyID = e.id
        t.written = t.panes.map { v in Written(pane: ObjectIdentifier(v), changes: v.session.withTerminal { $0.changes }) }
        var open = e
        open.closed = nil; open.byApp = false; open.group = ""; open.order = 0; open.updated = HistoryDate.now
        write([(open, t.panes.map { _ in nil })], store)
    }
    /// Una cerrada; las abiertas, aquí o en otra copia de la app, no se tocan.
    func delete(_ id: String) { if let store, let e = queue.sync(execute: { store.reopenable(id) == nil ? nil : store.delete(id) }) { failed(e) }; onChange?() }
    func clear() { if let store, let e = queue.sync(execute: { store.clear() }) { failed(e) }; onChange?() }
}

extension TerminalTab {
    /// Las divisiones, con cada panel por su posición.
    var layout: SavedPanes {
        func walk(_ t: SplitTree<ObjectIdentifier>) -> SavedPanes {
            switch t {
            case .leaf(let id): return .one(panes.firstIndex { ObjectIdentifier($0) == id } ?? 0)
            case .split(_, let axis, let ratio, let a, let b): return .split(axis: axis, ratio: min(max(ratio, 0.05), 0.95), a: walk(a), b: walk(b))
            }
        }
        return container.tree.map(walk) ?? .one(0)
    }
    /// Vuelve a abrir una pestaña guardada, con un shell nuevo en cada panel. Si alguno falla, no queda ninguno.
    convenience init(entry e: HistoryEntry, store: HistoryStore, config: Config) throws {
        var views: [TerminalView] = []
        do {
            for (i, p) in e.panes.enumerated() {
                let text = store.text(e.id, i) ?? ""
                views.append(try TerminalView(config: config, directory: Self.existing(p.directory), restore: text.isEmpty ? nil : (text, HistoryDate.note(e.closed ?? e.updated))))
            }
        } catch { views.forEach { $0.shutdown() }; throw error }
        func walk(_ p: SavedPanes) -> SplitTree<ObjectIdentifier> {
            switch p {
            case .one(let i): return .leaf(ObjectIdentifier(views[i]))
            case .split(let axis, let ratio, let a, let b): return .split(key: UUID(), axis: axis, ratio: ratio, a: walk(a), b: walk(b))
            }
        }
        self.init(config: config, panes: views, tree: walk(e.layout))
        name = e.name; color = e.color; pinned = e.pinned; group = e.tabGroup
        if let d = saved(for: e), Self.existing(d) == nil { missing = d }
    }
    private func saved(for e: HistoryEntry) -> String? { zip(panes, e.panes).first { $0.0 === active }?.1.directory }
    /// La carpeta, si sigue ahí.
    static func existing(_ d: String?) -> String? {
        var isDir: ObjCBool = false
        return d.flatMap { FileManager.default.fileExists(atPath: $0, isDirectory: &isDir) && isDir.boolValue ? $0 : nil }
    }
}

/// Una línea al pie de la ventana: lo que había abierto la última vez.
final class SessionNotice: NSView {
    static let height: CGFloat = 32
    private let open: () -> Void, dismiss: () -> Void
    let button: NSButton, closeButton: NSButton

    init(count: Int, open: @escaping () -> Void, dismiss: @escaping () -> Void) {
        self.open = open; self.dismiss = dismiss
        button = NSButton(title: count == 1 ? "Reabrir la pestaña de la última vez" : "Reabrir las \(count) pestañas de la última vez", target: nil, action: #selector(reopen))
        closeButton = NSButton(image: NSImage(systemSymbolName: "xmark", accessibilityDescription: "Cerrar aviso")!, target: nil, action: #selector(hide))
        super.init(frame: .zero)
        button.bezelStyle = .accessoryBarAction; button.controlSize = .small; button.font = .systemFont(ofSize: 12)
        closeButton.isBordered = false; closeButton.toolTip = "Cerrar aviso"; closeButton.contentTintColor = .secondaryLabelColor
        for b in [button, closeButton] { b.target = self; b.refusesFirstResponder = false; addSubview(b) }
    }
    required init?(coder: NSCoder) { fatalError() }
    override func layout() {
        super.layout()
        let s = button.fittingSize, side: CGFloat = 24
        button.frame = NSRect(x: 8, y: (bounds.height - s.height) / 2, width: max(0, min(s.width, bounds.width - side - 24)), height: s.height)
        closeButton.frame = NSRect(x: bounds.width - side - 6, y: (bounds.height - side) / 2, width: side, height: side)
    }
    @objc private func reopen() { open() }
    @objc private func hide() { dismiss() }
}
