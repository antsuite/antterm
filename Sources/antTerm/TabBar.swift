import AppKit
import TerminalCore

enum TabPosition: String { case top, left, right }

/// Coloca la barra y las pestañas. El borde de una barra vertical se puede arrastrar.
final class TabLayout: NSView {
    let bar: TabBar, pages = NSView()
    /// La vista de la pestaña elegida; las demás se colocan al elegirlas.
    var current: NSView? { didSet { needsLayout = true } }
    var position: TabPosition { didSet { bar.position = position; needsLayout = true; needsDisplay = true } }
    var width: CGFloat { didSet { needsLayout = true; needsDisplay = true } }
    var needsBar = false { didSet { if needsBar != oldValue { bar.isHidden = !needsBar; needsLayout = true; needsDisplay = true } } }
    var dividerColor = NSColor.separatorColor { didSet { if dividerColor != oldValue { needsDisplay = true } } }
    private var dragging = false
    /// Aviso al pie, encima de nada: el terminal le deja sitio.
    var notice: SessionNotice? { didSet { oldValue?.removeFromSuperview(); if let notice { addSubview(notice) }; needsLayout = true } }

    init(bar: TabBar, position: TabPosition, width: CGFloat) {
        self.bar = bar; self.position = position; self.width = width
        super.init(frame: .zero)
        bar.position = position
        addSubview(pages); addSubview(bar)
    }
    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }

    /// Lo que ocupa la barra, con su línea; el terminal conserva al menos 160 puntos.
    var barSize: NSSize {
        if !needsBar { return .zero }
        if position == .top { return NSSize(width: 0, height: TabBar.row + 1) }
        let w = min(max(width, 120), 400)
        return NSSize(width: (bounds.width > 0 ? max(0, min(w, bounds.width - 161)) : w) + 1, height: 0)
    }
    override func layout() {
        super.layout()
        let s = barSize, b = bounds
        bar.isHidden = !needsBar
        switch position {
        case .top:
            bar.frame = NSRect(x: 0, y: 0, width: b.width, height: max(0, s.height - 1))
            pages.frame = NSRect(x: 0, y: s.height, width: b.width, height: max(0, b.height - s.height))
        case .left:
            bar.frame = NSRect(x: 0, y: 0, width: max(0, s.width - 1), height: b.height)
            pages.frame = NSRect(x: s.width, y: 0, width: max(0, b.width - s.width), height: b.height)
        case .right:
            bar.frame = NSRect(x: b.width - max(0, s.width - 1), y: 0, width: max(0, s.width - 1), height: b.height)
            pages.frame = NSRect(x: 0, y: 0, width: max(0, b.width - s.width), height: b.height)
        }
        if let notice {
            let h = min(SessionNotice.height, pages.frame.height)
            pages.frame.size.height -= h
            notice.frame = NSRect(x: pages.frame.minX, y: pages.frame.maxY, width: pages.frame.width, height: h)
        }
        if let c = current, c.frame != pages.bounds { c.frame = pages.bounds }
        window?.invalidateCursorRects(for: self)
    }
    override func draw(_ r: NSRect) {
        guard needsBar else { return }
        dividerColor.setFill()
        switch position {
        case .top: NSRect(x: 0, y: bar.frame.maxY, width: bounds.width, height: 1).fill()
        case .left: NSRect(x: bar.frame.maxX, y: 0, width: 1, height: bounds.height).fill()
        case .right: NSRect(x: bar.frame.minX - 1, y: 0, width: 1, height: bounds.height).fill()
        }
    }
    private var handle: NSRect? {
        guard needsBar, position != .top else { return nil }
        return NSRect(x: (position == .left ? bar.frame.maxX : bar.frame.minX) - 3, y: 0, width: 6, height: bounds.height)
    }
    override func hitTest(_ p: NSPoint) -> NSView? {
        let q = superview.map { convert(p, from: $0) } ?? p
        return handle?.contains(q) == true ? self : super.hitTest(p)
    }
    override func mouseDown(with e: NSEvent) { dragging = handle?.contains(convert(e.locationInWindow, from: nil)) == true }
    override func mouseDragged(with e: NSEvent) {
        guard dragging else { return }
        let x = convert(e.locationInWindow, from: nil).x
        width = min(max(position == .left ? x : bounds.width - x, 120), 400)
    }
    override func mouseUp(with e: NSEvent) { dragging = false }
    override func resetCursorRects() { if let h = handle { addCursorRect(h, cursor: .resizeLeftRight) } }
}

/// La barra de pestañas, arriba o en vertical.
final class TabBar: NSView, NSTextFieldDelegate {
    static let row: CGFloat = 30, tall: CGFloat = 44, header: CGFloat = 28
    weak var owner: TerminalWindowController?
    var position = TabPosition.top { didSet { offset = 0; reload() } }
    private var items: [TabItem] = [], headers: [GroupHeader] = []
    private let heading = NSTextField(labelWithString: "FIJADAS"), line = NSView(), list = FlippedView()
    private lazy var add: NSButton = {
        let b = NSButton(title: "Nueva pestaña", image: NSImage(systemSymbolName: "plus", accessibilityDescription: nil)!, target: self, action: #selector(newTab))
        b.isBordered = false; b.font = .systemFont(ofSize: 12); b.contentTintColor = .secondaryLabelColor
        b.setAccessibilityLabel("Nueva pestaña"); b.toolTip = "Nueva pestaña"
        return b
    }()
    private var offset: CGFloat = 0, length: CGFloat = 0
    /// Fondo del terminal; de él salen los colores de la barra.
    private(set) var base: UInt32 = 0
    private(set) var theme = Theme()
    private(set) weak var renaming: TerminalTab?
    private(set) var renamingGroup: String?
    var isRenaming: Bool { renaming != nil || renamingGroup != nil }
    /// A mitad de un gesto no se cambia el orden por debajo.
    private(set) var isDragging = false
    private var field: NSTextField?
    /// La que estaba elegida al pulsar: sigue a la vista hasta soltar, para que nada se mueva bajo el puntero.
    private(set) weak var held: TerminalTab?
    /// Dónde empezó el gesto. El segundo clic de un doble clic es para lo mismo, aunque ahí haya ya otra cosa.
    private weak var pressed: Draggable?

    override init(frame: NSRect) {
        super.init(frame: frame)
        clipsToBounds = true
        heading.font = .systemFont(ofSize: 10, weight: .semibold); heading.textColor = .secondaryLabelColor
        line.wantsLayer = true
        addSubview(list)
        [heading, line, add].forEach(list.addSubview)
        setAccessibilityElement(true); setAccessibilityRole(.tabGroup); setAccessibilityLabel("Pestañas")
    }
    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }
    override var mouseDownCanMoveWindow: Bool { position == .top }
    private var vertical: Bool { position != .top }

    /// En vertical, siempre; arriba, solo si dice algo que el título de la ventana no diga.
    var isNeeded: Bool {
        guard let owner else { return false }
        return vertical || owner.tabs.count > 1 || isRenaming || owner.tabs.contains { $0.pinned || $0.name != nil || $0.color != nil || (!owner.byRepository && $0.group != nil) }
    }
    func setStyle(base: UInt32, theme: Theme) {
        guard base != self.base || theme != self.theme else { return }
        self.base = base; self.theme = theme
        line.layer?.backgroundColor = NSColor(rgb: TabLook(background: base, color: nil, selected: true).fill).cgColor
        needsDisplay = true; reload()
    }
    override func draw(_ r: NSRect) { NSColor(rgb: TabLook(background: base, color: nil, selected: false).fill).setFill(); bounds.fill() }

    // MARK: Contenido

    func reload() {
        guard let owner else { return }
        let old = items, oldHeaders = headers, groups = owner.groups
        items = owner.tabs.map { t in old.first { $0.tab === t } ?? TabItem(t, self) }
        headers = groups.map { g in oldHeaders.first { $0.key == g.key } ?? GroupHeader(g.key, self) }
        // Si se va lo que se arrastraba, puede que no llegue el final del gesto.
        if let p = pressed, !(items as [Draggable] + headers).contains(where: { $0 === p }) {
            pressed = nil; held = nil
            if isDragging { isDragging = false; DispatchQueue.main.async { [weak self] in self?.owner?.regroupIfNeeded() } }
        }
        old.filter { o in !items.contains { $0 === o } }.forEach { $0.removeFromSuperview() }
        oldHeaders.filter { o in !headers.contains { $0 === o } }.forEach { $0.removeFromSuperview() }
        (items as [NSView] + headers).filter { $0.superview == nil }.forEach(list.addSubview)
        for i in items {
            i.update(selected: i.tab === owner.current, vertical: vertical)
            i.isHidden = i.tab.map(owner.isTucked) ?? true
        }
        for (h, g) in zip(headers, groups) { h.update(g, vertical: vertical, renaming: renamingGroup == g.key) }
        needsLayout = true
    }
    override func layout() {
        super.layout()
        let pinned = items.filter { $0.tab?.pinned == true && $0.tab?.key == nil }, loose = items.filter { $0.tab?.key == nil }.count
        heading.isHidden = !vertical || pinned.isEmpty
        line.isHidden = pinned.isEmpty || pinned.count == loose
        var at: CGFloat = 0
        let shown = items.filter { !$0.isHidden }
        let widths = headers.map { vertical ? 0 : $0.wanted }
        let w = min(220, max(90, (bounds.width - Self.row - widths.reduce(0, +)) / CGFloat(max(1, shown.count)))).rounded(.down)
        if vertical {
            at = 4
            if !pinned.isEmpty { heading.frame = NSRect(x: 11, y: at + 5, width: max(0, bounds.width - 16), height: 14); at += 22 }
        }
        func place(_ v: TabItem) {
            guard !v.isHidden else { v.frame = .zero; return }
            v.frame = vertical ? NSRect(x: 0, y: at, width: bounds.width, height: Self.tall) : NSRect(x: at, y: 0, width: w, height: Self.row)
            at += vertical ? Self.tall : w
        }
        for (i, v) in items.prefix(loose).enumerated() {
            place(v)
            guard i + 1 == pinned.count, !line.isHidden else { continue }
            if vertical { line.frame = NSRect(x: 8, y: at + 4, width: max(0, bounds.width - 16), height: 1); at += 9 } else { line.frame = NSRect(x: at - 1, y: 6, width: 1, height: Self.row - 12) }
        }
        for (h, wide) in zip(headers, widths) {
            h.frame = vertical ? NSRect(x: 0, y: at, width: bounds.width, height: Self.header) : NSRect(x: at, y: 0, width: wide, height: Self.row)
            at += vertical ? Self.header : wide
            items.filter { $0.tab?.key == h.key }.forEach(place)
        }
        end = at
        if vertical {
            add.imagePosition = .imageLeading; add.alignment = .left
            add.frame = NSRect(x: 10, y: at, width: max(0, bounds.width - 16), height: Self.row); at += Self.row + 4
        } else {
            add.imagePosition = .imageOnly; add.alignment = .center
            add.frame = NSRect(x: at, y: 0, width: Self.row, height: Self.row); at += Self.row
        }
        length = at
        placeField()
        scroll(to: offset)
    }
    /// Donde acaba la última pestaña.
    private var end: CGFloat = 0
    private func scroll(to o: CGFloat) {
        offset = min(max(0, o), max(0, length - (vertical ? bounds.height : bounds.width)))
        list.frame = vertical ? NSRect(x: 0, y: -offset, width: bounds.width, height: max(length, bounds.height)) : NSRect(x: -offset, y: 0, width: max(length, bounds.width), height: bounds.height)
    }
    override func scrollWheel(with e: NSEvent) {
        let d = vertical || abs(e.scrollingDeltaY) > abs(e.scrollingDeltaX) ? e.scrollingDeltaY : e.scrollingDeltaX
        scroll(to: offset - d * (e.hasPreciseScrollingDeltas ? 1 : 10))
    }
    /// Desplaza lo justo para que la pestaña se vea entera.
    func reveal(_ t: TerminalTab) {
        layoutSubtreeIfNeeded()
        if let f = items.first(where: { $0.tab === t })?.frame { reveal(f) }
    }
    private func reveal(_ f: NSRect) {
        let (a, b, room) = vertical ? (f.minY, f.maxY, bounds.height) : (f.minX, f.maxX, bounds.width)
        if a < offset { scroll(to: a) } else if b > offset + room { scroll(to: b - room) }
    }
    /// En coordenadas de la barra; vacío si está plegada.
    func frame(of t: TerminalTab) -> NSRect {
        layoutSubtreeIfNeeded()
        return items.first { $0.tab === t && !$0.isHidden }.map { convert($0.bounds, from: $0) } ?? .zero
    }
    func frame(ofGroup key: String) -> NSRect {
        layoutSubtreeIfNeeded()
        return headers.first { $0.key == key }.map { convert($0.bounds, from: $0) } ?? .zero
    }
    @objc private func newTab() { AppDelegate.shared.perform("new_tab", from: owner?.current) }

    // MARK: Ratón

    private func along(_ p: NSPoint) -> CGFloat { vertical ? p.y : p.x }
    private func middle(_ f: NSRect) -> CGFloat { vertical ? f.midY : f.midX }
    private func start(_ f: NSRect) -> CGFloat { vertical ? f.minY : f.minX }
    fileprivate func drag(_ i: TabItem, to e: NSEvent) {
        guard let t = i.tab, let owner else { return }
        isDragging = true
        layoutSubtreeIfNeeded()
        let p = along(list.convert(e.locationInWindow, from: nil))
        // Las plegadas cuentan donde está su cabecera.
        let before = items.filter { o in
            guard o !== i else { return false }
            return (o.isHidden ? headers.first { $0.key == o.tab?.key }.map { middle($0.frame) } : middle(o.frame)).map { $0 < p } == true
        }.count
        // Fuera de los grupos: por debajo de todos, o por encima de la mitad de la primera cabecera.
        var group: String?
        if p < end { for (n, h) in headers.enumerated() where (n == 0 ? middle(h.frame) : start(h.frame)) <= p { group = h.key } }
        owner.drop(t, at: before, in: group)
    }
    fileprivate func drag(_ h: GroupHeader, to e: NSEvent) {
        isDragging = true
        layoutSubtreeIfNeeded()
        let p = along(list.convert(e.locationInWindow, from: nil))
        let ends = headers.dropFirst().map { start($0.frame) } + [end]
        let before = zip(headers, ends).filter { $0.0 !== h && (start($0.0.frame) + $0.1) / 2 < p }.count
        owner?.moveGroup(h.key, to: before)
    }
    fileprivate func began(_ v: Draggable) { pressed = v; held = owner?.current }
    fileprivate func doubleClicked(_ v: Draggable) {
        switch pressed ?? v {
        case let h as GroupHeader: owner?.toggleFold(h.key); beginRename(group: h.key) // deshace el plegado del primer clic
        case let i as TabItem: if let t = i.tab { beginRename(t) }
        default: break
        }
    }
    fileprivate func ended() {
        if held != nil { held = nil; reload() }
        if isDragging { isDragging = false; owner?.regroupIfNeeded() }
    }
    fileprivate func menu(for t: TerminalTab) -> NSMenu {
        let m = NSMenu()
        m.addItem(BlockItem("Renombrar…") { [weak self] in self?.beginRename(t) })
        let colors = NSMenu(), c = NSMenuItem(title: "Color", action: nil, keyEquivalent: "")
        for k in TabColor.all {
            let i = BlockItem(k.label) { [weak self] in self?.owner?.setColor(t, k) }
            let rgb = theme.color(k)
            i.image = NSImage(size: NSSize(width: 12, height: 12), flipped: false) { NSColor(rgb: rgb).setFill(); NSBezierPath(ovalIn: $0.insetBy(dx: 1, dy: 1)).fill(); return true }
            i.state = t.color == k ? .on : .off; colors.addItem(i)
        }
        colors.addItem(.separator())
        let none = BlockItem("Ninguno") { [weak self] in self?.owner?.setColor(t, nil) }
        none.state = t.color == nil ? .on : .off; colors.addItem(none)
        c.submenu = colors; m.addItem(c)
        if let owner, !owner.byRepository {
            let groups = NSMenu(), g = NSMenuItem(title: "Mover a grupo", action: nil, keyEquivalent: "")
            for o in owner.groups {
                let i = BlockItem(o.name) { [weak self] in self?.owner?.setGroup(t, o.key) }
                i.state = t.group == o.key ? .on : .off; groups.addItem(i)
            }
            if groups.numberOfItems > 0 { groups.addItem(.separator()) }
            groups.addItem(BlockItem("Nuevo grupo…") { [weak self] in self?.owner?.newGroup(t) })
            if t.group != nil { groups.addItem(BlockItem("Sacar del grupo") { [weak self] in self?.owner?.setGroup(t, nil) }) }
            g.submenu = groups; m.addItem(g)
        }
        m.addItem(BlockItem(t.pinned ? "Soltar pestaña" : "Fijar pestaña") { [weak self] in self?.owner?.setPinned(t, !t.pinned) })
        m.addItem(.separator())
        m.addItem(BlockItem("Cerrar pestaña") { [weak self] in self?.owner?.requestClose(t) })
        return m
    }
    fileprivate func menu(forGroup key: String) -> NSMenu? {
        guard let owner, let g = owner.groups.first(where: { $0.key == key }) else { return nil }
        let m = NSMenu()
        m.addItem(BlockItem(g.folded ? "Desplegar" : "Plegar") { [weak self] in self?.owner?.toggleFold(key) })
        if !owner.byRepository {
            m.addItem(BlockItem("Renombrar…") { [weak self] in self?.beginRename(group: key) })
            m.addItem(BlockItem("Deshacer grupo") { [weak self] in self?.owner?.ungroup(key) })
        }
        m.addItem(.separator())
        m.addItem(BlockItem("Cerrar sus pestañas") { [weak self] in self?.owner?.closeGroup(key) })
        return m
    }

    // MARK: Nombre

    func beginRename(_ t: TerminalTab) {
        endRename(save: true)
        guard let owner, owner.tabs.contains(where: { $0 === t }) else { return }
        renaming = t
        edit(t.name ?? "", placeholder: t.automaticTitle, label: "Nombre de la pestaña")
    }
    func beginRename(group key: String) {
        endRename(save: true)
        guard let owner, !owner.byRepository, owner.groups.contains(where: { $0.key == key }) else { return }
        renamingGroup = key
        edit(key, placeholder: key, label: "Nombre del grupo")
    }
    private func edit(_ text: String, placeholder: String, label: String) {
        reload()
        (superview as? TabLayout)?.needsBar = true
        superview?.layoutSubtreeIfNeeded(); layoutSubtreeIfNeeded()
        if let r = edited?.frame { reveal(r) }
        let f = NSTextField(string: text)
        f.placeholderString = placeholder
        f.font = .systemFont(ofSize: 12); f.isBezeled = false; f.drawsBackground = true; f.focusRingType = .default
        f.cell?.isScrollable = true; f.cell?.wraps = false
        f.setAccessibilityLabel(label)
        f.delegate = self
        field = f; list.addSubview(f); placeField()
        f.selectText(nil) // también le da el foco
    }
    private var edited: NSView? { renamingGroup.flatMap { k in headers.first { $0.key == k } } ?? renaming.flatMap { t in items.first { $0.tab === t } } }
    private func placeField() {
        guard let f = field, let r = edited?.frame else { return }
        let y = vertical && renaming != nil ? r.minY + 13 : r.midY
        f.frame = NSRect(x: r.minX + 8, y: y - 9, width: max(20, r.width - 16), height: 18)
    }
    func endRename(save: Bool) {
        guard isRenaming, let f = field else { return }
        // Antes de quitar el campo: al perder el foco vuelve a llamar aquí.
        let t = renaming, g = renamingGroup
        renaming = nil; renamingGroup = nil; field = nil
        let text = f.stringValue, focused = f.currentEditor() != nil
        f.delegate = nil; f.removeFromSuperview()
        if save, let g { owner?.renameGroup(g, to: text) } else if save, let t { owner?.rename(t, text) } else { reload() }
        owner?.regroupIfNeeded()
        (superview as? TabLayout)?.needsBar = isNeeded
        if focused, let c = owner?.current { c.focus(c.active) }
    }
    func control(_ c: NSControl, textView: NSTextView, doCommandBy s: Selector) -> Bool {
        switch s {
        case #selector(NSResponder.insertNewline(_:)): endRename(save: true); return true
        case #selector(NSResponder.cancelOperation(_:)): endRename(save: false); return true
        default: return false
        }
    }
    func controlTextDidEndEditing(_ n: Notification) { endRename(save: true) }
}

private final class FlippedView: NSView { override var isFlipped: Bool { true } }

/// Opción de menú con su acción.
private final class BlockItem: NSMenuItem {
    private let run: () -> Void
    init(_ title: String, _ run: @escaping () -> Void) {
        self.run = run
        super.init(title: title, action: #selector(go), keyEquivalent: "")
        target = self
    }
    required init(coder: NSCoder) { fatalError() }
    @objc private func go() { run() }
}
private func symbol(_ name: String, _ size: CGFloat, _ weight: NSFont.Weight = .regular) -> NSImage? {
    NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: size, weight: weight))
}
private func show(_ m: Notice.Mark?, in f: NSTextField) {
    f.isHidden = m == nil; f.stringValue = m?.symbol ?? ""
    f.textColor = switch m { case .done: .systemGreen; case .failed: .systemRed; default: .systemBlue }
}

/// Lo común a una pestaña y a la cabecera de un grupo: distinguir un clic de un arrastre.
private class Draggable: NSView {
    fileprivate weak var bar: TabBar?
    private var start: NSPoint?
    private(set) var moved = false
    override var isFlipped: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
    override func mouseDown(with e: NSEvent) { start = e.locationInWindow; moved = false }
    override func mouseDragged(with e: NSEvent) {
        guard let s = start, bar?.isRenaming == false else { return }
        if !moved, hypot(e.locationInWindow.x - s.x, e.locationInWindow.y - s.y) < 4 { return }
        moved = true
        dragged(to: e)
    }
    override func mouseUp(with e: NSEvent) { start = nil; bar?.ended() }
    func dragged(to e: NSEvent) {}
}

/// La cabecera de un grupo: un clic lo pliega.
private final class GroupHeader: Draggable {
    let key: String
    private let label = NSTextField(labelWithString: ""), count = NSTextField(labelWithString: ""), mark = NSTextField(labelWithString: ""), arrow = NSImageView()

    init(_ key: String, _ b: TabBar) {
        self.key = key
        super.init(frame: .zero)
        bar = b
        label.font = .systemFont(ofSize: 11, weight: .semibold); label.lineBreakMode = .byTruncatingMiddle
        count.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        mark.font = .systemFont(ofSize: 12, weight: .bold); mark.alignment = .center
        for f in [label, count] { f.textColor = .secondaryLabelColor }
        arrow.contentTintColor = .secondaryLabelColor
        [arrow, label, count, mark].forEach(addSubview)
        setAccessibilityElement(true); setAccessibilityRole(.disclosureTriangle)
    }
    required init?(coder: NSCoder) { fatalError() }

    func update(_ g: TabGroup, vertical: Bool, renaming: Bool) {
        label.stringValue = g.name; label.isHidden = renaming; toolTip = g.detail
        count.stringValue = g.folded ? "\(g.count)" : ""; count.isHidden = !g.folded || renaming
        show(renaming ? nil : g.mark, in: mark)
        arrow.image = symbol(g.folded ? "chevron.right" : "chevron.down", 9, .semibold); arrow.isHidden = renaming
        setAccessibilityLabel("Grupo \(g.name), \(g.count) \(g.count == 1 ? "pestaña" : "pestañas")" + (g.mark.map { ", " + $0.label } ?? ""))
        setAccessibilityValue(g.folded ? 0 : 1); setAccessibilityDisclosed(!g.folded)
        needsLayout = true
    }
    /// Ancho con la barra arriba.
    var wanted: CGFloat { min(180, 34 + label.intrinsicContentSize.width.rounded(.up) + (count.isHidden ? 0 : 6 + count.intrinsicContentSize.width.rounded(.up)) + (mark.isHidden ? 0 : 18) + 6) }
    override func layout() {
        super.layout()
        let h = bounds.height, n = count.isHidden ? 0 : count.intrinsicContentSize.width.rounded(.up)
        var right = bounds.width - 6
        arrow.frame = NSRect(x: 8, y: (h - 12) / 2, width: 12, height: 12)
        if !mark.isHidden { right -= 16; mark.frame = NSRect(x: right, y: (h - 16) / 2, width: 16, height: 16) }
        if n > 0 { right -= n; count.frame = NSRect(x: right, y: (h - 14) / 2, width: n, height: 14); right -= 6 }
        label.frame = NSRect(x: 24, y: (h - 14) / 2, width: max(0, right - 24), height: 14)
    }
    override func hitTest(_ p: NSPoint) -> NSView? { super.hitTest(p) == nil ? nil : self }
    override func mouseDown(with e: NSEvent) {
        super.mouseDown(with: e)
        if e.clickCount == 2 { bar?.doubleClicked(self) } else { bar?.endRename(save: true); bar?.began(self) }
    }
    override func mouseUp(with e: NSEvent) {
        let click = !moved
        super.mouseUp(with: e)
        if click, e.clickCount != 2 { bar?.owner?.toggleFold(key) }
    }
    override func dragged(to e: NSEvent) { bar?.drag(self, to: e) }
    override func menu(for e: NSEvent) -> NSMenu? { bar?.menu(forGroup: key) }
    override func accessibilityPerformPress() -> Bool { bar?.owner?.toggleFold(key); return true }
}

/// Una pestaña en la barra.
private final class TabItem: Draggable {
    weak var tab: TerminalTab?
    private let label = NSTextField(labelWithString: ""), detail = NSTextField(labelWithString: ""), branch = NSImageView(), pin = NSImageView(), close = NSButton(), mark = NSTextField(labelWithString: "")
    private var vertical = false, look = TabLook(background: 0, color: nil, selected: false), plain = true

    init(_ t: TerminalTab, _ b: TabBar) {
        tab = t
        super.init(frame: .zero)
        bar = b
        label.lineBreakMode = .byTruncatingMiddle; detail.lineBreakMode = .byTruncatingMiddle; detail.font = .systemFont(ofSize: 11)
        pin.image = symbol("pin.fill", 10); branch.image = symbol("arrow.triangle.branch", 9)
        close.image = symbol("xmark", 9, .medium)
        close.isBordered = false; close.imagePosition = .imageOnly; close.target = self; close.action = #selector(closeTab)
        close.toolTip = "Cerrar pestaña"
        mark.font = .systemFont(ofSize: 12, weight: .bold); mark.alignment = .center
        [label, detail, branch, pin, close, mark].forEach(addSubview)
        setAccessibilityElement(true); setAccessibilityRole(.radioButton)
    }
    required init?(coder: NSCoder) { fatalError() }

    func update(selected: Bool, vertical: Bool) {
        guard let t = tab, let bar else { return }
        self.vertical = vertical; plain = !selected && t.color == nil
        look = TabLook(background: bar.base, color: t.color.map(bar.theme.color), selected: selected)
        let (about, isBranch) = t.detail
        if label.stringValue != t.title { label.stringValue = t.title }
        if detail.stringValue != about { detail.stringValue = about }
        let tip = about.isEmpty ? t.title : t.title + "\n" + about
        if toolTip != tip { toolTip = tip }
        label.textColor = NSColor(rgb: look.text); detail.textColor = NSColor(rgb: look.detail)
        for v in [pin, branch] { v.contentTintColor = detail.textColor }
        close.contentTintColor = detail.textColor
        label.font = .systemFont(ofSize: 12, weight: selected ? .medium : .regular)
        label.isHidden = bar.renaming === t
        detail.isHidden = !vertical || about.isEmpty; branch.isHidden = detail.isHidden || !isBranch
        pin.isHidden = !t.pinned || label.isHidden; close.isHidden = t.pinned || label.isHidden
        show(label.isHidden ? nil : t.mark, in: mark)
        setAccessibilityLabel([t.title, about.isEmpty ? nil : (isBranch ? "rama " : "") + about, t.mark?.label, t.pinned ? "fijada" : nil, t.color?.label.lowercased()].compactMap { $0 }.joined(separator: ", "))
        setAccessibilityValue(selected ? 1 : 0)
        close.setAccessibilityLabel("Cerrar pestaña \(t.title)")
        needsLayout = true; needsDisplay = true
    }
    override func layout() {
        super.layout()
        let h = bounds.height, top = vertical ? (detail.isHidden ? (h - 16) / 2 : 6) : (h - 16) / 2, edge: CGFloat = vertical ? 13 : 11, left = edge + (pin.isHidden ? 0 : 16)
        pin.frame = NSRect(x: edge - 2, y: top + 1, width: 14, height: 14)
        close.frame = NSRect(x: bounds.width - (vertical ? 28 : 24), y: (h - 18) / 2, width: 18, height: 18)
        let right = close.isHidden ? bounds.width - edge : close.frame.minX - 2
        mark.frame = NSRect(x: right - 16, y: top, width: 16, height: 16)
        label.frame = NSRect(x: left, y: top, width: max(0, right - (mark.isHidden ? 2 : 18) - left), height: 16)
        let from = edge + (branch.isHidden ? 0 : 15)
        branch.frame = NSRect(x: edge, y: 24, width: 12, height: 12)
        detail.frame = NSRect(x: from, y: 23, width: max(0, right - 2 - from), height: 14)
    }
    override func draw(_ r: NSRect) {
        guard !plain else { return }
        NSColor(rgb: look.fill).setFill()
        if vertical { NSBezierPath(roundedRect: bounds.insetBy(dx: 5, dy: 1.5), xRadius: 6, yRadius: 6).fill() } else { bounds.fill() }
    }
    override func hitTest(_ p: NSPoint) -> NSView? {
        guard let v = super.hitTest(p) else { return nil }
        return v === close ? close : self
    }
    override func mouseDown(with e: NSEvent) {
        super.mouseDown(with: e)
        guard let t = tab, let bar else { return }
        if e.clickCount == 2 { bar.doubleClicked(self) } else { bar.endRename(save: true); bar.began(self); bar.owner?.select(t) }
    }
    override func dragged(to e: NSEvent) { bar?.drag(self, to: e) }
    override func menu(for e: NSEvent) -> NSMenu? { tab.flatMap { bar?.menu(for: $0) } }
    override func accessibilityPerformPress() -> Bool { if let t = tab { bar?.owner?.select(t) }; return true }
    @objc private func closeTab() { if let t = tab { bar?.owner?.requestClose(t) } }
}
