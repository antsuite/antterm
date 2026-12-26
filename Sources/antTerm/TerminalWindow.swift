import AppKit
import TerminalCore

/// Contenedor que coloca los paneles según el `SplitTree` y permite arrastrar divisores.
final class SplitContainer: NSView {
    var tree: SplitTree<ObjectIdentifier>? { didSet { needsLayout = true; needsDisplay = true } }
    var zoomed: ObjectIdentifier? { didSet { needsLayout = true } }
    var dividerColor = NSColor.separatorColor { didSet { needsDisplay = true } }
    private var dragging: SplitTree<ObjectIdentifier>.Divider?

    override var isFlipped: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
    override func layout() {
        super.layout()
        guard let tree else { return }
        let l = tree.layout(in: bounds)
        for v in subviews {
            let id = ObjectIdentifier(v)
            v.isHidden = zoomed != nil && zoomed != id
            if let z = zoomed { if z == id { v.frame = bounds } } else if let f = l.panes[id], v.frame != f { v.frame = f }
        }
        window?.invalidateCursorRects(for: self)
    }
    override func draw(_ r: NSRect) {
        guard zoomed == nil else { return }
        dividerColor.setFill()
        tree?.layout(in: bounds).dividers.forEach { $0.rect.fill() }
    }
    private func divider(at p: NSPoint) -> SplitTree<ObjectIdentifier>.Divider? {
        zoomed != nil ? nil : tree?.layout(in: bounds).dividers.first { $0.rect.insetBy(dx: $0.axis == .horizontal ? -3 : 0, dy: $0.axis == .vertical ? -3 : 0).contains(p) }
    }
    override func hitTest(_ point: NSPoint) -> NSView? {
        let p = superview.map { convert(point, from: $0) } ?? point
        return bounds.contains(p) && divider(at: p) != nil ? self : super.hitTest(point)
    }
    override func mouseDown(with e: NSEvent) { dragging = divider(at: convert(e.locationInWindow, from: nil)) }
    override func mouseDragged(with e: NSEvent) {
        guard let d = dragging else { return }
        let p = convert(e.locationInWindow, from: nil)
        tree = tree?.settingRatio(d.key, d.axis == .horizontal ? (p.x - d.parent.minX) / d.parent.width : (p.y - d.parent.minY) / d.parent.height)
    }
    override func mouseUp(with e: NSEvent) { dragging = nil }
    override func resetCursorRects() {
        guard zoomed == nil else { return }
        for d in tree?.layout(in: bounds).dividers ?? [] {
            addCursorRect(d.rect.insetBy(dx: d.axis == .horizontal ? -3 : 0, dy: d.axis == .vertical ? -3 : 0), cursor: d.axis == .horizontal ? .resizeLeftRight : .resizeUpDown)
        }
    }
}

extension NSColor {
    convenience init(rgb c: UInt32) { self.init(srgbRed: CGFloat(c >> 16 & 0xFF) / 255, green: CGFloat(c >> 8 & 0xFF) / 255, blue: CGFloat(c & 0xFF) / 255, alpha: 1) }
}

/// Un grupo de pestañas tal como lo enseña su cabecera.
struct TabGroup {
    let key: String, name: String, detail: String, count: Int, folded: Bool
    /// Lo que esconde plegado.
    let mark: Notice.Mark?
}

/// Una ventana con sus pestañas.
final class TerminalWindowController: NSWindowController, NSWindowDelegate {
    private(set) var tabs: [TerminalTab] = []
    private(set) var current: TerminalTab
    let bar = TabBar()
    let content: TabLayout
    private var closing = false
    private(set) var byRepository: Bool

    init(tabs first: [TerminalTab], config: Config) {
        current = first.last!
        byRepository = config.tabGroups == "repository"
        content = TabLayout(bar: bar, position: TabPosition(rawValue: config.tabPosition) ?? .top, width: config.tabBarWidth)
        let w = NSWindow(contentRect: .zero, styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        super.init(window: w)
        w.delegate = self
        w.isRestorable = false // no guarda estado fuera del proyecto
        w.isReleasedWhenClosed = false
        w.tabbingMode = .disallowed
        w.titlebarAppearsTransparent = true
        w.contentMinSize = NSSize(width: 160, height: 60)
        bar.owner = self
        for t in first { adopt(t); tabs.append(t); foldIfNeeded(t) }
        regroup()
        content.needsBar = bar.isNeeded
        let size = current.active!.contentSize(cols: config.windowCols, rows: config.windowRows), extra = content.barSize
        w.setContentSize(NSSize(width: size.width + extra.width, height: size.height + extra.height))
        w.contentView = content
        w.initialFirstResponder = current.active
        show(current)
        w.center()
    }
    required init?(coder: NSCoder) { fatalError() }

    // MARK: Pestañas

    private func adopt(_ t: TerminalTab) { t.owner = self; content.pages.addSubview(t.root) }
    private func show(_ t: TerminalTab) {
        let old = current
        current = t
        content.current = t.root
        t.isShown = true
        content.layoutSubtreeIfNeeded()
        t.updatePanel()
        if !bar.isRenaming { t.focus(t.active) } // si no, lo escrito acabaría en el shell
        if old !== t { old.isShown = false }
        t.restyle()
        window?.title = t.title
        refreshBar()
        if !bar.isRenaming { bar.reveal(t) }
        AppDelegate.shared.notifier.seen(t)
    }
    private func refreshBar() {
        bar.reload()
        content.needsBar = bar.isNeeded
    }
    /// Detrás de la actual; en qué grupo lo dice la propia pestaña.
    func insert(_ t: TerminalTab) {
        bar.endRename(save: true)
        adopt(t)
        t.key = wantedKey(t); foldIfNeeded(t)
        // En otro grupo, al final: así no lo adelanta a los demás.
        let at = t.key == current.key ? (tabs.firstIndex { $0 === current } ?? tabs.count - 1) + 1 : tabs.count
        tabs.append(t)
        reorder(Groups.drop(slots, from: tabs.count - 1, to: at, group: t.key))
        show(t)
    }
    func select(_ t: TerminalTab) { if t !== current, tabs.contains(where: { $0 === t }) { bar.endRename(save: true); show(t) } }
    func setPinned(_ t: TerminalTab, _ on: Bool) {
        guard t.pinned != on else { return }
        t.pinned = on
        regroup(); changed()
    }
    func setColor(_ t: TerminalTab, _ c: TabColor?) { t.color = c; changed() }
    func rename(_ t: TerminalTab, _ s: String) { t.name = Tabs.cleanName(s); changed() }
    private func changed() { refreshBar(); AppDelegate.shared.tabsChanged(); tabs.forEach(AppDelegate.shared.recorder.changed) }

    // MARK: Grupos

    /// Plegados, por modo: los del otro esperan a que se vuelva a él.
    private var folded: [Bool: Set<String>] = [:]
    var slots: [Groups.Slot] { tabs.map { Groups.Slot(pinned: $0.pinned, group: $0.key) } }
    private func wantedKey(_ t: TerminalTab) -> String? { byRepository ? t.place?.root : t.group }
    private func reorder(_ order: [Int]) { let old = tabs; tabs = order.map { old[$0] } }
    /// Coloca cada pestaña en su grupo.
    private func regroup() {
        for t in tabs { t.key = wantedKey(t) }
        reorder(Groups.arrange(slots))
        forgetFolded()
    }
    private func forgetFolded() { folded[byRepository]?.formIntersection(tabs.compactMap(\.key)) }
    private var labels: (keys: [String], names: [String]) = ([], [])
    /// En su orden.
    var groups: [TabGroup] {
        var keys: [String] = []
        for k in tabs.compactMap(\.key) where keys.last != k { keys.append(k) }
        if keys != labels.keys { labels = (keys, byRepository ? Groups.labels(keys) : keys) }
        return zip(keys, labels.names).map { k, n in
            let own = tabs.filter { $0.key == k }
            return TabGroup(key: k, name: n, detail: byRepository ? (k as NSString).abbreviatingWithTildeInPath : n, count: own.count, folded: isShut(k),
                            mark: isShut(k) ? Groups.worst(own.filter(isTucked).compactMap(\.mark)) : nil)
        }
    }
    private func isShut(_ key: String) -> Bool { folded[byRepository]?.contains(key) == true }
    /// Un grupo a mano, aunque ahora se vean los de repositorio.
    func isFolded(_ group: String) -> Bool { folded[false]?.contains(group) == true }
    /// Escondida en un grupo plegado. La elegida siempre se ve.
    func isTucked(_ t: TerminalTab) -> Bool { t !== current && t !== bar.held && t.key.map(isShut) == true }
    private func foldIfNeeded(_ t: TerminalTab) { if t.startsFolded, let g = t.group { folded[false, default: []].insert(g) }; t.startsFolded = false }

    func toggleFold(_ key: String) {
        guard tabs.contains(where: { $0.key == key }) else { return }
        if folded[byRepository, default: []].remove(key) == nil { folded[byRepository]!.insert(key) }
        refreshBar(); AppDelegate.shared.tabsChanged()
    }
    func setGroup(_ t: TerminalTab, _ name: String?) {
        if name == nil { bar.endRename(save: true) }
        guard !byRepository, t.group != name, let from = tabs.firstIndex(where: { $0 === t }) else { return }
        let order = Groups.drop(slots, from: from, to: tabs.count, group: name)
        t.group = name; t.key = name
        reorder(order); regroup(); changed()
    }
    /// Uno nuevo con esa pestaña, con el nombre listo para escribir.
    func newGroup(_ t: TerminalTab, adding other: TerminalTab? = nil) {
        guard !byRepository, tabs.contains(where: { $0 === t }) else { return }
        let taken = Set(tabs.compactMap(\.group))
        let name = (1...).lazy.map { $0 == 1 ? "Grupo" : "Grupo \($0)" }.first { !taken.contains($0) }!
        setGroup(t, name)
        if let other { setGroup(other, name) }
        bar.beginRename(group: name)
    }
    /// Con el nombre de otro, se unen.
    func renameGroup(_ old: String, to s: String) {
        guard !byRepository, let new = Tabs.cleanName(s), new != old else { bar.reload(); return }
        let joins = tabs.contains { $0.group == new }
        if folded[false]?.remove(old) != nil, !joins { folded[false]!.insert(new) }
        for t in tabs where t.group == old { t.group = new }
        regroup(); changed()
    }
    func ungroup(_ key: String) {
        guard !byRepository else { return }
        bar.endRename(save: false)
        for t in tabs where t.group == key { t.group = nil }
        regroup(); changed()
    }
    func moveGroup(_ key: String, to: Int) {
        let order = Groups.move(slots, group: key, to: to)
        guard order != Array(tabs.indices) else { return }
        reorder(order); changed()
    }
    /// Suelta una pestaña arrastrada. Por repositorio, cada una es del suyo: solo cambia el orden.
    func drop(_ t: TerminalTab, at: Int, in group: String?) {
        guard let from = tabs.firstIndex(where: { $0 === t }), !byRepository || group == t.key else { return }
        let order = Groups.drop(slots, from: from, to: at, group: group)
        guard order != Array(tabs.indices) || t.key != group else { return }
        if !byRepository { t.group = group }
        t.key = group
        reorder(order); forgetFolded(); changed()
    }
    func drop(_ t: TerminalTab, on target: Groups.Target) {
        switch target {
        case .between(let to, let group, _): drop(t, at: to, in: group)
        case .into(let key): setGroup(t, key)
        case .onto(let n):
            let o = tabs[n]
            guard let g = o.group else { return newGroup(o, adding: t) }
            drop(t, at: tabs.filter { $0 !== t }.firstIndex { $0 === o }! + 1, in: g)
        }
    }
    func closeGroup(_ key: String) {
        let own = tabs.filter { $0.key == key }, busy = own.flatMap(\.busyPanes).first { $0.config.confirmClose }, pinned = own.contains(where: \.pinned)
        guard let g = groups.first(where: { $0.key == key }) else { return }
        guard pinned || busy != nil else { remove(own); return }
        ask(own.count == 1 ? "¿Cerrar la pestaña de «\(g.name)»?" : "¿Cerrar las \(own.count) pestañas de «\(g.name)»?",
            [pinned ? "Las fijadas dejarán de abrirse al iniciar antTerm." : nil, busy.map(Self.running)].compactMap { $0 }.joined(separator: "\n")) { [weak self] in
            guard let self else { return }
            self.remove(self.tabs.filter { t in own.contains { $0 === t } })
        }
    }
    /// Cambió la carpeta o la rama de una pestaña.
    func placeChanged(_ t: TerminalTab) { bar.reload(); regroupIfNeeded(); t.settled = true }
    /// A mitad de un arrastre o de un nombre, espera a que acabe.
    func regroupIfNeeded() {
        guard byRepository, !bar.isDragging, !bar.isRenaming, tabs.contains(where: { $0.key != wantedKey($0) }) else { return }
        // La que cambia de sitio va al final de su grupo, sin alterar el orden de los demás. La primera vez que se sabe
        // dónde está, en cambio, conserva su posición: al abrir la ventana llegan en cualquier orden.
        for t in tabs where t.key != wantedKey(t) && t.settled {
            let key = wantedKey(t)
            reorder(Groups.drop(slots, from: tabs.firstIndex { $0 === t }!, to: tabs.count, group: key))
            t.key = key
        }
        regroup(); refreshBar()
        bar.reveal(current)
    }

    /// Cierra la pestaña sin preguntar. Si estaba fijada, se olvida, salvo que `keep` la deje para la próxima vez.
    func remove(_ t: TerminalTab, keep: Bool = false) { remove([t], keep: keep) }
    private func remove(_ gone: [TerminalTab], keep: Bool = false) {
        let gone = gone.filter { t in tabs.contains { $0 === t } }
        guard !gone.isEmpty else { return }
        let isGone = { (t: TerminalTab) in gone.contains { $0 === t } }
        if let r = bar.renaming, isGone(r) { bar.endRename(save: false) }
        if let g = bar.renamingGroup, !tabs.contains(where: { $0.key == g && !isGone($0) }) { bar.endRename(save: false) }
        AppDelegate.shared.recorder.close(gone)
        let at = tabs.firstIndex(where: isGone)!
        if keep { gone.filter(\.pinned).forEach { AppDelegate.shared.park($0.saved) } }
        tabs.removeAll(where: isGone)
        gone.forEach { $0.shutdown() }
        if tabs.isEmpty { closing = true; window?.close(); return }
        forgetFolded()
        if isGone(current) { show(tabs[min(at, tabs.count - 1)]) }
        gone.forEach { $0.root.removeFromSuperview() }
        changed()
    }
    /// Una fijada pregunta siempre; las demás, si algo sigue en marcha.
    func requestClose(_ t: TerminalTab) {
        let busy = t.busyPanes.first { $0.config.confirmClose }
        guard t.pinned || busy != nil else { remove(t); return }
        ask(t.pinned ? "¿Cerrar la pestaña fijada «\(t.title)»?" : "¿Cerrar?",
            [t.pinned ? "Dejará de abrirse al iniciar antTerm." : nil, busy.map(Self.running)].compactMap { $0 }.joined(separator: "\n")) { [weak self] in self?.remove(t) }
    }
    private static func running(_ v: TerminalView) -> String { "«\(v.session.foregroundName ?? "Un proceso")» sigue en ejecución y se terminará." }
    func confirm(_ busy: [TerminalView], _ go: @escaping () -> Void) {
        guard let v = busy.first(where: { $0.config.confirmClose }) else { go(); return }
        ask("¿Cerrar?", Self.running(v), go)
    }
    private func ask(_ title: String, _ text: String, _ go: @escaping () -> Void) {
        guard let w = window else { return }
        let a = NSAlert()
        a.messageText = title; a.informativeText = text
        a.addButton(withTitle: "Cerrar"); a.addButton(withTitle: "Cancelar")
        a.beginSheetModal(for: w) { if $0 == .alertFirstButtonReturn { go() } }
    }
    var busyPanes: [TerminalView] { tabs.flatMap(\.busyPanes) }

    // MARK: Aspecto

    func restyle(_ t: TerminalTab) {
        guard t === current, let w = window, let v = t.active else { return }
        let look = NSAppearance.Name(rawValue: t.isDark ? NSAppearance.Name.darkAqua.rawValue : NSAppearance.Name.aqua.rawValue)
        if w.appearance?.name != look { w.appearance = NSAppearance(named: look) }
        let o = v.config.backgroundOpacity
        w.isOpaque = o >= 1
        w.backgroundColor = o >= 1 ? t.background : t.background.withAlphaComponent(max(o, 0.01))
        content.dividerColor = t.container.dividerColor
        bar.setStyle(base: v.backgroundColor, theme: v.theme)
    }
    func titleChanged(_ t: TerminalTab) {
        if t === current, window?.title != t.title { window?.title = t.title }
        bar.reload()
    }
    /// Posición y ancho nuevos; el ancho arrastrado se respeta si la configuración no lo cambia.
    func apply(_ c: Config, old: Config) {
        if c.tabBarWidth != old.tabBarWidth { content.width = c.tabBarWidth }
        content.position = TabPosition(rawValue: c.tabPosition) ?? .top
        if (c.tabGroups == "repository") != byRepository {
            bar.endRename(save: true)
            byRepository.toggle()
            regroup()
        }
        refreshBar()
        content.layoutSubtreeIfNeeded()
        current.updatePanel()
    }

    // MARK: Acciones

    func perform(_ action: String, in t: TerminalTab) {
        let parts = action.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
        let name = parts[0], arg = parts.count > 1 ? parts[1] : ""
        if t.active?.perform(name, arg) == true { return }
        func go(_ i: Int) { if tabs.indices.contains(i) { select(tabs[i]) } }
        let at = tabs.firstIndex { $0 === current } ?? 0
        switch name {
        case "close_tab": requestClose(t)
        case "close_window": window?.performClose(nil)
        case "next_tab": go((at + 1) % max(1, tabs.count))
        case "previous_tab": go((at + tabs.count - 1) % max(1, tabs.count))
        case "last_tab": go(tabs.count - 1)
        case "goto_tab": go((Int(arg) ?? 1) - 1)
        case "rename_tab": bar.beginRename(t)
        case "toggle_tab_pin": setPinned(t, !t.pinned)
        case "new_tab_group": newGroup(t)
        case "ungroup_tab": setGroup(t, nil)
        case "toggle_tab_group": if let k = t.key { toggleFold(k) }
        case "tab_color": if let c = TabColor(arg) { setColor(t, c) } else if arg == "none" { setColor(t, nil) }
        case "toggle_fullscreen": window?.toggleFullScreen(nil)
        default: t.perform(name, arg)
        }
    }

    // MARK: Ventana

    func windowDidResize(_ n: Notification) { content.layoutSubtreeIfNeeded(); current.updatePanel() }
    func windowDidBecomeKey(_ n: Notification) { current.git.refresh(); current.panes.forEach { $0.focusChanged() }; AppDelegate.shared.notifier.seen(current) }
    func windowDidResignKey(_ n: Notification) { current.panes.forEach { $0.focusChanged() } }
    func windowDidChangeOcclusionState(_ n: Notification) { current.redrawAll() }
    func windowShouldClose(_ w: NSWindow) -> Bool {
        if closing || busyPanes.isEmpty { return true }
        confirm(busyPanes) { [weak self] in self?.closing = true; self?.window?.close() }
        return false
    }
    func windowWillClose(_ n: Notification) {
        bar.endRename(save: true)
        AppDelegate.shared.closing(self) // recuerda las fijadas antes de cerrar sus shells
        tabs.forEach { $0.shutdown() }
    }
}
