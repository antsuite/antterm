import AppKit
import TerminalCore

/// Una pestaña: sus paneles, su panel Git y cómo se presenta en la barra.
final class TerminalTab: TerminalViewDelegate {
    let container = SplitContainer()
    let root: SidebarLayout
    let git: GitPanelModel
    private(set) var panes: [TerminalView] = []
    private(set) weak var active: TerminalView?
    weak var owner: TerminalWindowController? { didSet { git.window = window } }
    var window: NSWindow? { owner?.window }

    /// nil: título automático.
    var name: String? { didSet { showTitle() } }
    var color: TabColor?
    var pinned = false
    /// El grupo que le puso el usuario; se conserva aunque ahora se agrupe por repositorio.
    var group: String?
    /// Con el que está colocada en la barra: el suyo o la raíz de su repositorio.
    var key: String?
    /// Vuelve de una sesión anterior con su grupo plegado.
    var startsFolded = false
    /// Ya se leyó dónde está alguna vez.
    var settled = false
    /// Lo que pasó en ella sin que se mirara.
    var mark: Notice.Mark? { didSet { owner?.bar.reload() } }
    private(set) var automaticTitle = "antTerm"
    var title: String { name ?? automaticTitle }
    private var lastDirectory: String?
    /// La carpeta de una fijada que ahora no existe (un disco sin montar): se conserva mientras el shell no vaya a otra.
    var missing: String?
    /// Lo que hace falta para volver a abrirla otro día.
    var saved: SavedTab {
        if let d = active?.session.workingDirectory {
            lastDirectory = d
            if missing != nil, Tabs.moved(d, configured: active?.config.workingDirectory) { missing = nil }
        }
        return SavedTab(name: name, color: color, directory: missing ?? lastDirectory, history: historyID,
                        group: group, folded: group.map { owner?.isFolded($0) ?? startsFolded } ?? false)
    }

    // Lo que lleva el histórico (`Recorder`).
    /// Su entrada; nil si aún no se ha guardado.
    var historyID: String?
    var written: [Recorder.Written] = [], lastEntry: HistoryEntry?
    var savedAt = Date.distantPast, savedBytes = 0, saveTimer: Timer?

    convenience init(config: Config, directory: String?, fontSize: Double? = nil) throws {
        let first = try TerminalView(config: config, directory: directory, fontSize: fontSize)
        self.init(config: config, panes: [first], tree: .leaf(ObjectIdentifier(first)))
    }
    init(config: Config, panes: [TerminalView], tree: SplitTree<ObjectIdentifier>, activePane: Int? = nil) {
        git = GitPanelModel(pullRequests: config.gitPullRequests)
        root = SidebarLayout(main: container, side: GitPanelHost(model: git), width: config.gitPanelWidth)
        git.focusTerminal = { [weak self] in self?.focus(self?.active) }
        git.repositoryChanged = { [weak self] in self?.updatePanel() }
        root.isHidden = true
        panes.forEach(add); container.tree = tree
        active = activePane.map { panes[$0] } ?? pane(tree.leaves[0])
        lastDirectory = active?.directory
        restyle()
    }

    /// Solo la pestaña elegida se ve, se dibuja y lee su repositorio.
    var isShown = false {
        didSet {
            root.isHidden = !isShown
            if isShown { updatePanel() }
            git.isVisible = isShown && root.isSideVisible
        }
    }
    // MARK: Rama

    /// Repositorio y rama del panel activo.
    private(set) var place: Place?
    /// La segunda línea: la rama o, sin ella, la carpeta.
    var detail: (text: String, isBranch: Bool) {
        if let b = place?.branch { return (b, true) }
        return (((missing ?? lastPlace ?? lastDirectory ?? "") as NSString).abbreviatingWithTildeInPath, false)
    }
    private var lastPlace: String?, lookup: Lookup?
    private enum Lookup { case waiting, running, again }
    /// Las pruebas la sustituyen.
    static var findPlace: @Sendable (String) -> Place? = { Place(directory: $0) }
    /// Lee la rama en segundo plano. Una lectura a la vez: si el disco no responde, queda lo último que se supo.
    func refreshPlace() {
        guard lookup == nil else { if lookup == .running { lookup = .again }; return }
        lookup = .waiting
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            guard let self, let v = self.active else { return }
            self.lookup = .running
            let dir = v.session.workingDirectory, find = Self.findPlace
            DispatchQueue.global(qos: .utility).async { [weak self] in
                let p = dir.flatMap(find)
                DispatchQueue.main.async {
                    guard let self else { return }
                    let again = self.lookup == .again
                    self.lookup = nil
                    // Si mientras tanto se pasó a otro panel, vale la lectura siguiente.
                    if v === self.active, dir != nil, p != self.place || dir != self.lastPlace { self.place = p; self.lastPlace = dir; self.owner?.placeChanged(self) }
                    if again || v !== self.active { self.refreshPlace() }
                }
            }
        }
    }
    /// Una pestaña nueva empieza en la carpeta de otra: hasta leer la suya, es el mismo sitio.
    func inherit(_ t: TerminalTab) { group = t.group; place = t.place; lastPlace = t.lastPlace; settled = t.settled }

    func shutdown() { saveTimer?.invalidate(); git.close(); panes.forEach { $0.shutdown() } }

    private func add(_ v: TerminalView) { v.delegate = self; panes.append(v); container.addSubview(v) }
    private func pane(_ id: ObjectIdentifier?) -> TerminalView? { panes.first { ObjectIdentifier($0) == id } }

    func focus(_ v: TerminalView?) { if let v { active = v; window?.makeFirstResponder(v) } }

    /// Fondo del panel activo; con él se colorean la ventana y las barras.
    private(set) var background = NSColor.black
    private(set) var isDark = true
    func shade(_ f: CGFloat) -> NSColor { background.blended(withFraction: f, of: isDark ? .white : .black) ?? background }
    func restyle() {
        guard let v = active else { return }
        let c = v.backgroundColor
        isDark = luminance(c) < 0.5
        background = NSColor(rgb: c)
        container.dividerColor = shade(0.25)
        root.dividerColor = container.dividerColor
        let side = shade(0.05)
        if git.background != side { git.background = side }
        owner?.restyle(self)
    }

    // MARK: Panel Git

    /// nil: según la configuración; si el usuario usa el atajo, manda su elección.
    private var panelChoice: Bool?
    func updatePanel() {
        guard isShown else { return }
        let auto = active?.config.gitPanel == "auto" && git.repo != nil && root.bounds.width >= 700
        let show = panelChoice ?? auto
        guard root.isSideVisible != show else { return }
        if !show, let r = window?.firstResponder as? NSView, r.isDescendant(of: root.side) { focus(active) }
        root.isSideVisible = show
        git.isVisible = show
    }
    private func followDirectory() { git.follow(active?.session.workingDirectory) }

    // MARK: Paneles

    /// Con `command`, un programa en lugar del shell.
    func split(_ d: Direction, command: [String]? = nil, directory: String? = nil) {
        guard let v = active, let tree = container.tree else { return }
        container.zoomed = nil
        do {
            let n = try TerminalView(config: v.config, directory: directory ?? v.session.workingDirectory, fontSize: v.currentFontSize, command: command)
            add(n)
            container.tree = tree.splitting(ObjectIdentifier(v), with: ObjectIdentifier(n), toward: d)
            container.layoutSubtreeIfNeeded()
            focus(n)
        } catch { NSAlert(error: error).runModal() }
        redrawAll()
    }
    func redrawAll() { panes.forEach { $0.scheduleFrame() } }

    func close(_ v: TerminalView, keep: Bool = false) {
        guard let i = panes.firstIndex(where: { $0 === v }) else { return }
        if panes.count == 1 { owner?.remove(self, keep: keep); return }
        let order = container.tree?.leaves ?? []
        let at = order.firstIndex(of: ObjectIdentifier(v)) ?? 0
        let wasActive = active === v
        AppDelegate.shared.recorder.closePane(v, of: self)
        panes.remove(at: i); v.shutdown(); v.removeFromSuperview()
        container.zoomed = nil
        container.tree = container.tree?.removing(ObjectIdentifier(v))
        container.layoutSubtreeIfNeeded()
        if wasActive { focus(pane(container.tree?.leaves[max(0, at - 1)])) }
        redrawAll()
        AppDelegate.shared.recorder.changed(self)
    }

    var busyPanes: [TerminalView] { panes.filter { !$0.hasExited && $0.session.isBusy } }

    // MARK: Acciones

    func perform(_ name: String, _ arg: String) {
        switch name {
        case "new_split":
            split(Direction(rawValue: arg) ?? ((active?.bounds.width ?? 0) > (active?.bounds.height ?? 0) ? .right : .down))
        case "goto_split":
            guard let v = active, let tree = container.tree, panes.count > 1 else { return }
            container.zoomed = nil
            if let d = Direction(rawValue: arg) { focus(pane(tree.neighbor(of: ObjectIdentifier(v), d, in: container.bounds))) } else {
                let l = tree.leaves, i = l.firstIndex(of: ObjectIdentifier(v)) ?? 0
                focus(pane(l[(i + (arg == "previous" ? l.count - 1 : 1)) % l.count]))
            }
        case "resize_split":
            let p = arg.split(separator: ",")
            guard let v = active, p.count == 2, let d = Direction(rawValue: String(p[0])), let px = Double(p[1]) else { return }
            container.tree = container.tree?.resizing(ObjectIdentifier(v), d, by: px, in: container.bounds)
        case "toggle_git_panel":
            panelChoice = !root.isSideVisible
            followDirectory(); updatePanel()
        case "equalize_splits": container.tree = container.tree?.equalized()
        case "toggle_split_zoom":
            guard let v = active, panes.count > 1 else { return }
            container.zoomed = container.zoomed == nil ? ObjectIdentifier(v) : nil
            container.needsDisplay = true
        case "close_surface":
            guard let v = active else { return }
            if panes.count == 1 { owner?.requestClose(self) } else { owner?.confirm(busyPanes.filter { $0 === v }) { [weak self] in self?.close(v) } }
        default: break
        }
    }

    // MARK: Delegados

    func terminal(_ v: TerminalView, perform action: String) { active = v; AppDelegate.shared.perform(action, from: self) }
    func terminal(_ v: TerminalView, run command: [String], in directory: String?) { active = v; split(.right, command: command, directory: directory) }
    func terminalFocused(_ v: TerminalView) { if panes.contains(where: { $0 === v }) { active = v; updateTitle(); restyle(); redrawAll(); followDirectory() } }
    func terminalExited(_ v: TerminalView) { close(v, keep: v.failedToStart) }
    func terminalChanged(_ v: TerminalView) {
        if v === active { updateTitle(); restyle(); followDirectory() } else { _ = v.directory }
        AppDelegate.shared.recorder.changed(self)
        if v.session.used { AppDelegate.shared.hideNotice() }
    }
    func terminalCleared(_ v: TerminalView) { AppDelegate.shared.recorder.flush(self) }
    private func updateTitle() {
        guard let v = active else { return }
        let t = v.title
        if automaticTitle != t { automaticTitle = t; showTitle() }
        refreshPlace()
        if pinned { AppDelegate.shared.tabsChanged() } // la carpeta se recuerda
    }
    private func showTitle() { owner?.titleChanged(self) }
}
