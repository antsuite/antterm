import AppKit
import TerminalCore

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuItemValidation {
    static let shared = AppDelegate()
    private(set) var windows: [TerminalWindowController] = []
    var tabs: [TerminalTab] { windows.flatMap(\.tabs) }
    private(set) var config = Config()
    var smokeDirectory: String?
    private var appearance: NSKeyValueObservation?

    func applicationDidFinishLaunching(_ n: Notification) {
        guard Renderer.isAvailable else {
            let a = NSAlert(); a.messageText = tr("app.needs_metal"); a.informativeText = tr("app.no_gpu"); a.runModal()
            exit(1)
        }
        // Repetición de teclas en lugar del menú de acentos; solo en memoria.
        UserDefaults.standard.register(defaults: ["ApplePressAndHoldEnabled": false])
        NSWindow.allowsAutomaticWindowTabbing = false // las pestañas son propias
        config = Config.load()
        buildMenus()
        appearance = NSApp.observe(\.effectiveAppearance) { [weak self] _, _ in
            DispatchQueue.main.async { self?.tabs.flatMap(\.panes).forEach { $0.appearanceChanged() } }
        }
        if let dir = smokeDirectory { SmokeTest(dir).run(); return }
        notifier.start()
        let updates = Timer(timeInterval: 3600, repeats: true) { [weak self] _ in
            self?.checkUpdates(automatic: true)
        }
        RunLoop.main.add(updates, forMode: .common)
        checkUpdates(automatic: true)
        startHistory()
        loadPinned()
        perform("new_window")
        offerSession()
        NSApp.activate()
        showErrors()
        // Un cambio de rama hecho en otra app.
        let t = Timer(timeInterval: 3, repeats: true) { [weak self] _ in if NSApp.isActive { self?.tabs.forEach { $0.refreshPlace() } } }
        t.tolerance = 1; RunLoop.main.add(t, forMode: .common)
    }
    func applicationDidBecomeActive(_ n: Notification) { windows.forEach { notifier.seen($0.current) } } // puede llegar después que el teclado a la ventana
    func applicationShouldTerminateAfterLastWindowClosed(_ a: NSApplication) -> Bool { false }
    func applicationShouldHandleReopen(_ a: NSApplication, hasVisibleWindows v: Bool) -> Bool { if !v { perform("new_window") }; return true }
    func applicationSupportsSecureRestorableState(_ a: NSApplication) -> Bool { true }
    func applicationShouldTerminate(_ a: NSApplication) -> NSApplication.TerminateReply {
        let busy = windows.flatMap(\.busyPanes)
        if smokeDirectory == nil, config.confirmClose, !busy.isEmpty {
            let al = NSAlert()
            al.messageText = tr("app.quit_title")
            al.informativeText = tr("app.quit_text", ["n": busy.count])
            al.addButton(withTitle: tr("app.quit")); al.addButton(withTitle: tr("common.cancel"))
            if al.runModal() != .alertFirstButtonReturn { return .terminateCancel }
        }
        if !quitting { recorder.close(tabs, byApp: true) }
        tabsChanged(); quitting = true // al terminar sus shells, las fijadas no se olvidan
        notifier.finish()
        tabs.flatMap(\.panes).forEach { $0.shutdown() }
        return .terminateNow
    }

    var current: TerminalWindowController? {
        (NSApp.keyWindow ?? NSApp.mainWindow)?.windowController as? TerminalWindowController ?? (isKey(history) ? history?.target : isKey(tasks) ? tasks?.target : nil) ?? windows.last
    }
    /// La ventana con el teclado; las pruebas, que corren detrás de otras apps, la fijan.
    weak var testKeyWindow: NSWindow?
    private func isKey(_ c: NSWindowController?) -> Bool { c?.window.map { (testKeyWindow ?? NSApp.keyWindow) === $0 } ?? false }
    /// El histórico o las tareas, si tienen el teclado.
    private var front: NSWindowController? { [history, tasks].first { isKey($0) } ?? nil }
    /// Lo que no actúa sobre un terminal concreto.
    private static let general: Set = ["new_window", "open_workspace", "new_tab", "reopen_tab", "reopen_session", "show_history", "quit", "check_updates", "open_config", "reload_config"]

    let notifier = Notifier()

    // MARK: Pestañas fijadas

    /// Las que no están en ninguna ventana: al arrancar, todas; después, las de ventanas cerradas.
    private(set) var parked: [SavedTab] = []
    private var stored: [SavedTab] = [], quitting = false, warned = false
    func loadPinned() { parked = Tabs.load(); stored = parked }
    /// Guarda las fijadas si algo cambió.
    func tabsChanged() {
        let now = parked + tabs.filter(\.pinned).map(\.saved)
        guard !quitting, now != stored else { return }
        stored = now
        if let e = Tabs.save(now), !warned { warned = true; alert(tr("app.pins_not_saved"), e) }
    }
    func park(_ s: SavedTab) { parked.append(s) }
    /// Para las pruebas.
    func unpark(_ name: String) { parked.removeAll { $0.name == name }; tabsChanged() }
    func closing(_ c: TerminalWindowController) {
        guard !quitting else { return }
        recorder.close(c.tabs)
        if c.content.notice != nil { hideNotice() }
        parked += c.tabs.filter(\.pinned).map(\.saved)
        windows.removeAll { $0 === c }
        tabsChanged()
    }
    private func recall(_ t: TerminalTab, _ s: SavedTab) { t.name = s.name; t.color = s.color; t.group = s.group; t.startsFolded = s.folded; t.pinned = true }
    /// Abre las que esperaban ventana; las que fallen siguen guardadas.
    private func restorePinned() -> [TerminalTab] {
        var open: [TerminalTab] = [], failed: [SavedTab] = [], reason = ""
        for s in parked {
            let dir = TerminalTab.existing(s.directory)
            do {
                if let e = s.history.flatMap({ recorder.store?.reopenable($0) }), !tabs.contains(where: { $0.historyID == e.id }) {
                    let t = try openEntry(e)
                    recall(t, s)
                    open.append(t); continue
                }
                let t = try TerminalTab(config: config, directory: dir)
                recall(t, s)
                if dir == nil { t.missing = s.directory }
                open.append(t)
            } catch { failed.append(s); reason = "\(error)" }
        }
        parked = failed
        if !failed.isEmpty { DispatchQueue.main.async { self.alert(tr("app.pins_not_opened", ["n": failed.count]), reason + "\n" + tr("app.pins_kept")) } }
        return open
    }

    // MARK: Histórico

    private(set) lazy var recorder = Recorder { [weak self] in self?.alert(tr("app.history_not_saved"), $0 + "\n" + tr("app.works_without_history")) }
    /// Las que había abiertas al acabar la vez anterior.
    private var lastSession: [String] = []
    func startHistory() {
        recorder.apply(config, tabs: tabs)
        lastSession = recorder.store?.lastSession().map(\.id) ?? []
    }
    private func openEntry(_ e: HistoryEntry) throws -> TerminalTab {
        let t = try TerminalTab(entry: e, store: recorder.store!, config: config)
        recorder.adopt(t, e)
        return t
    }
    private(set) var history: HistoryWindowController?
    private func showHistory(from c: TerminalWindowController?) {
        guard recorder.store != nil else { alert(tr("app.history_off"), tr("app.history_off_text")); return }
        if history == nil { history = HistoryWindowController(recorder: recorder) }
        history!.show(over: c)
    }

    // MARK: Tareas del proyecto

    private(set) var tasks: TasksWindowController?
    /// Las lanzadas desde que se abrió la app, la última delante.
    private(set) var recentTasks: [String] = []
    private func showTasks(from c: TerminalWindowController?) {
        guard let c, let v = c.current.active, let dir = v.session.workingDirectory else { NSSound.beep(); return }
        if tasks == nil { tasks = TasksWindowController() }
        tasks!.show(over: c, pane: v, directory: dir)
    }
    /// En el panel si su prompt está vacío y sigue en esa carpeta; si no, en una pestaña nueva.
    func launch(_ t: ProjectTask, in directory: String, pane: TerminalView?, over window: TerminalWindowController?, newTab: Bool) {
        let tab = tabs.first { t in t.panes.contains { $0 === pane } }
        if !newTab, let pane, let tab, let c = tab.owner, pane.session.workingDirectory == directory, pane.launch(t) {
            c.window?.makeKeyAndOrderFront(nil); c.select(tab); tab.focus(pane)
        } else {
            guard let c = tab?.owner ?? window ?? windows.last, let n = makeTab(like: tab ?? c.current, in: directory) else { return }
            n.inherit(tab ?? c.current)
            c.insert(n); c.window?.makeKeyAndOrderFront(nil); n.focus(n.active)
            n.active?.session.runWhenReady(t, in: directory)
        }
        recentTasks = Array(([t.id] + recentTasks.filter { $0 != t.id }).prefix(50))
    }

    private var remaining: [HistoryEntry] { lastSession.compactMap { recorder.store?.reopenable($0) }.filter { e in !tabs.contains { $0.historyID == e.id } } }
    func offerSession() {
        let n = remaining.count
        guard n > 0, let c = current else { return }
        hideNotice()
        c.content.notice = SessionNotice(count: n, open: { [weak self] in self?.perform("reopen_session") }, dismiss: { [weak self] in self?.hideNotice() })
    }
    func hideNotice() {
        for c in windows where c.content.notice != nil {
            let focused = (c.window?.firstResponder as? NSView)?.isDescendant(of: c.content.notice!) == true
            c.content.notice = nil
            if focused { c.current.focus(c.current.active) }
        }
    }
    /// Las abre en la ventana actual, o en una nueva, y deja elegida la última. Lo que falle sigue en el histórico.
    func reopen(_ entries: [HistoryEntry], in window: TerminalWindowController? = nil) {
        guard !entries.isEmpty else { NSSound.beep(); return }
        var open: [TerminalTab] = [], failed = 0, reason = ""
        for e in entries {
            do { open.append(try openEntry(e)) } catch { failed += 1; reason = "\(error)" }
        }
        // Una fijada que esperaba ventana ya está aquí.
        parked.removeAll { p in p.history != nil && open.contains { $0.historyID == p.history } }
        if let c = window ?? current {
            open.forEach { c.insert($0) }
            c.window?.makeKeyAndOrderFront(nil)
        } else if !open.isEmpty { show(restorePinned() + open, from: nil) }
        tabsChanged(); history?.model.reload()
        if remaining.isEmpty { hideNotice() }
        if failed > 0 { alert(tr("app.tabs_not_reopened", ["n": failed]), reason + "\n" + tr("app.still_in_history")) }
    }

    func alert(_ title: String, _ text: String) {
        guard smokeDirectory == nil else { print("AVISO: \(title): \(text)"); return }
        let a = NSAlert(); a.messageText = title; a.informativeText = text
        if let w = current?.window { a.beginSheetModal(for: w) } else { a.runModal() }
    }

    // MARK: Acciones

    func perform(_ action: String, from source: TerminalTab? = nil) {
        let c = source?.owner ?? current, t = source ?? c?.current
        switch action {
        case "new_window": openWindow(from: t)
        case "new_tab": if let c { newTab(in: c, from: t) } else { openWindow(from: nil) }
        case "reopen_tab": reopen(recorder.store?.lastGroup() ?? [], in: c)
        case "command_palette":
            guard let c, let w = c.window, w.attachedSheet == nil else { return }
            let panel = PalettePanel(config: config, tab: c.current, canReopen: !remaining.isEmpty)
            w.beginSheet(panel) { [weak self, weak c] _ in
                guard let self, let c, windows.contains(where: { $0 === c }) else { return }
                c.current.focus(c.current.active)
                if let action = panel.choice { perform(action, from: c.current) }
            }
        case "save_workspace": workspace(save: true)
        case "open_workspace": workspace(save: false)
        case "show_history": showHistory(from: c)
        case "show_tasks": showTasks(from: c)
        case "reopen_session": reopen(remaining, in: c)
        case "quit": NSApp.terminate(nil)
        case "check_updates": checkUpdates()
        case "open_config": openConfig()
        case "reload_config": reload()
        case let a where a.hasPrefix("tab_position:"): setBar("tab-position", String(a.dropFirst(13)))
        case let a where a.hasPrefix("tab_groups:"): setBar("tab-groups", String(a.dropFirst(11)))
        default: if let c, let t { c.perform(action, in: t) }
        }
    }
    private func makeTab(like t: TerminalTab?, in directory: String? = nil) -> TerminalTab? {
        do { return try TerminalTab(config: config, directory: directory ?? t?.active?.session.workingDirectory, fontSize: t?.active?.currentFontSize) } catch {
            alert(tr("app.no_terminal"), "\(error)"); return nil
        }
    }
    private func newTab(in c: TerminalWindowController, from t: TerminalTab?) { if let n = makeTab(like: t) { if let t { n.inherit(t) }; c.insert(n) } }
    private func openWindow(from t: TerminalTab?) {
        let restored = windows.isEmpty ? restorePinned() : []
        let all = restored + [makeTab(like: t)].compactMap { $0 }
        if !all.isEmpty { show(all, from: t) }
    }
    private func show(_ all: [TerminalTab], from t: TerminalTab?) {
        let c = TerminalWindowController(tabs: all, config: config)
        windows.append(c)
        if let o = t?.window { c.window?.setFrameTopLeftPoint(NSPoint(x: o.frame.minX + 24, y: o.frame.maxY - 24)) }
        c.window?.makeKeyAndOrderFront(nil)
        c.current.focus(c.current.active)
    }
    /// Cambia la barra al momento y lo guarda en la configuración, sin tocar el resto.
    private func setBar(_ key: String, _ value: String) {
        let old = config
        switch key {
        case "tab-position": guard TabPosition(rawValue: value) != nil else { return }; config.tabPosition = value
        default: guard ["manual", "repository"].contains(value) else { return }; config.tabGroups = value
        }
        windows.forEach { $0.apply(config, old: old) }
        if let e = Config.save(key, value, template: Self.template) { alert(tr("app.config_not_saved"), e + "\n" + tr("app.this_session_only")) }
    }
    /// Lo que se escribe al crear la configuración, en el idioma de la app.
    private static var template: String { Bundle.main.path(forResource: Language.current == "es" ? "config.es.example" : "config.example", ofType: nil).flatMap { try? String(contentsOfFile: $0, encoding: .utf8) } ?? tr("app.config_header") + "\n" }
    func reload(_ c: Config = Config.load()) {
        let old = config
        config = c
        buildMenus()
        windows.forEach { $0.apply(c, old: old) }
        tabs.flatMap(\.panes).forEach { $0.apply(c) }
        if c.tabHistory != old.tabHistory || c.tabHistoryDays != old.tabHistoryDays || c.tabHistorySize != old.tabHistorySize { recorder.apply(c, tabs: tabs); tabsChanged() }
        notifier.apply(c)
        showErrors()
    }
    /// Lo que no se pudo aplicar de la configuración.
    var problems: [String] {
        config.errors + (FontSet.resolve(config.fontFamily, 12) == nil ? [tr("app.font_missing", ["name": config.fontFamily])] : [])
    }
    private func showErrors() {
        guard !problems.isEmpty, smokeDirectory == nil else { return }
        let a = NSAlert()
        a.messageText = tr("app.config_errors")
        a.informativeText = problems.prefix(12).joined(separator: "\n") + "\n\n" + tr("app.config_rest_applied")
        if let w = current?.window { a.beginSheetModal(for: w) } else { a.runModal() }
    }
    private var checkingUpdates = false
    private func checkUpdates(automatic: Bool = false) {
        if automatic && !config.updateCheck { return }
        guard !checkingUpdates else { return }
        checkingUpdates = true
        DispatchQueue.global(qos: .utility).async {
            let result = Updates.check(automatic: automatic)
            DispatchQueue.main.async {
                self.checkingUpdates = false
                if automatic && (!self.config.updateCheck || result?.isEmpty != false) { return }
                guard let version = result else { return self.alert("antTerm", tr("updates.error")) }
                guard !version.isEmpty else { return self.alert("antTerm", tr("updates.latest")) }
                let dialog = NSAlert()
                dialog.messageText = tr("updates.new", ["version": version])
                let app = Bundle.main.bundleURL.resolvingSymlinksInPath()
                let brew = ["/opt/homebrew", "/usr/local"].contains { prefix in
                    let link = URL(fileURLWithPath: prefix + "/Caskroom/antterm/" + (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "") + "/antTerm.app")
                    return link.resolvingSymlinksInPath() == app
                }
                dialog.informativeText = brew ? tr("updates.detail") : tr("updates.direct")
                dialog.addButton(withTitle: tr("updates.view"))
                dialog.addButton(withTitle: tr("common.cancel"))
                if dialog.runModal() == .alertFirstButtonReturn,
                   let url = URL(string: "https://github.com/antsuite/antterm/releases/tag/v\(version)") {
                    NSWorkspace.shared.open(url)
                }
            }
        }
    }
    private func openConfig() {
        let path = Config.defaultPath, fm = FileManager.default
        if !fm.fileExists(atPath: path) {
            do {
                try fm.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
                try Self.template.write(toFile: path, atomically: true, encoding: .utf8)
            } catch { NSAlert(error: error).runModal(); return }
        }
        NSWorkspace.shared.open([URL(fileURLWithPath: path)], withApplicationAt: URL(fileURLWithPath: "/System/Applications/TextEdit.app"), configuration: NSWorkspace.OpenConfiguration())
    }

    // MARK: Menús

    private static func item(_ title: String, _ action: String, _ c: Config) -> NSMenuItem {
        let i = NSMenuItem(title: title, action: #selector(menuAction(_:)), keyEquivalent: "")
        i.target = shared; i.representedObject = action
        // Atajo más corto asignado a la acción.
        if let t = Shortcuts.trigger(action, in: c) {
            // El menú se quedaría con la tecla también cuando es del programa, como en vim: esos los atiende la vista.
            if !["next_error", "previous_error"].contains(action) { (i.keyEquivalent, i.keyEquivalentModifierMask) = Shortcuts.menuKey(t) }
        }
        return i
    }
    private static func isBar(_ a: String) -> Bool { a.hasPrefix("tab_position:") || a.hasPrefix("tab_groups:") }
    @objc func menuAction(_ i: NSMenuItem) {
        guard let a = i.representedObject as? String else { return }
        // Si se está escribiendo en el campo de búsqueda, el portapapeles va al campo.
        if let editor = NSApp.keyWindow?.firstResponder as? NSText {
            switch a {
            case "copy_to_clipboard": editor.copy(nil); return
            case "paste_from_clipboard": editor.paste(nil); return
            case "select_all": editor.selectAll(nil); return
            default: break
            }
        }
        // Delante del histórico o de las tareas, los atajos no tocan el terminal que queda detrás.
        if let front, !Self.general.contains(a), !Self.isBar(a) {
            if a.hasPrefix("close_") || a == "show_tasks" && front === tasks { front.close() } else { NSSound.beep() }
            return
        }
        perform(a)
    }
    func validateMenuItem(_ i: NSMenuItem) -> Bool {
        guard let a = i.representedObject as? String else { return true }
        if let t = current?.current {
            if a == "toggle_tab_pin" { i.title = t.pinned ? tr("tabs.unpin") : tr("tabs.pin") }
            if a.hasPrefix("tab_color:") { i.state = a == "tab_color:" + (t.color?.id ?? "none") ? .on : .off }
        }
        if a == "reopen_session" { return !remaining.isEmpty }
        if Self.isBar(a) { i.state = ["tab_position:" + config.tabPosition, "tab_groups:" + config.tabGroups].contains(a) ? .on : .off; return true }
        if a == "new_tab_group" || a == "ungroup_tab" { return front == nil && config.tabGroups == "manual" && (a == "new_tab_group" ? current != nil : current?.current.group != nil) }
        if let front { return Self.general.contains(a) || a.hasPrefix("close_") || a == "show_tasks" && front === tasks || ["copy_to_clipboard", "paste_from_clipboard", "select_all"].contains(a) }
        return current != nil || Self.general.contains(a)
    }
    private static func menu(_ title: String, _ items: [(String, String)?], _ c: Config) -> NSMenu {
        let m = NSMenu(title: title)
        for i in items { m.addItem(i.map { item($0.0, $0.1, c) } ?? .separator()) }
        return m
    }
    /// `card`: acciones de la tarjeta sobre la que se abre.
    static func contextMenu(_ c: Config, card: [NSMenuItem] = [], file: [NSMenuItem] = []) -> NSMenu {
        let m = menu("", [(tr("menu.copy"), "copy_to_clipboard"), (tr("menu.paste"), "paste_from_clipboard"), nil, (tr("menu.split_right"), "new_split:right"), (tr("menu.split_down"), "new_split:down"), nil,
                  (tr("menu.clear"), "clear_screen"), (tr("menu.reset"), "reset"), nil, (tr("menu.close_pane"), "close_surface")], c)
        if !card.isEmpty { for (i, item) in ([.separator()] + card).enumerated() { m.insertItem(item, at: 2 + i) } }
        if !file.isEmpty { for (i, item) in (file + [.separator()]).enumerated() { m.insertItem(item, at: i) } }
        return m
    }
    private func buildMenus() {
        let c = config, main = NSMenu()
        func add(_ m: NSMenu) { let i = NSMenuItem(title: m.title, action: nil, keyEquivalent: ""); i.submenu = m; main.addItem(i) }
        let app = Self.menu("antTerm", [(tr("menu.open_config"), "open_config"), (tr("menu.reload_config"), "reload_config"), nil], c)
        app.insertItem(NSMenuItem(title: tr("menu.about"), action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: ""), at: 0)
        app.insertItem(Self.item(tr("menu.updates"), "check_updates", c), at: 1)
        app.insertItem(.separator(), at: 2)
        app.addItem(NSMenuItem(title: tr("menu.hide"), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h"))
        app.addItem(.separator()); app.addItem(Self.item(tr("menu.quit"), "quit", c))
        add(app)
        add(Self.menu(tr("menu.file"), [(tr("menu.new_window"), "new_window"), (tr("menu.new_tab"), "new_tab"), nil,
                                  (tr("workspace.save"), "save_workspace"), (tr("workspace.open"), "open_workspace"), nil,
                                  (tr("menu.reopen_tab"), "reopen_tab"), (tr("menu.reopen_session"), "reopen_session"), (tr("menu.history"), "show_history"), nil, (tr("menu.tasks"), "show_tasks"), nil, (tr("menu.split_right"), "new_split:right"), (tr("menu.split_down"), "new_split:down"), nil,
                                  (tr("menu.close_pane"), "close_surface"), (tr("menu.close_tab"), "close_tab"), (tr("menu.close_window"), "close_window")], c))
        let edit = Self.menu(tr("menu.edit"), [(tr("menu.copy"), "copy_to_clipboard"), (tr("menu.paste"), "paste_from_clipboard"), (tr("menu.select_all"), "select_all"), nil,
                                  (tr("menu.find"), "start_search"), (tr("menu.next_match"), "navigate_search:next"), (tr("menu.previous_match"), "navigate_search:previous"), nil,
                                  (tr("menu.next_error"), "next_error"), (tr("menu.previous_error"), "previous_error")], c)
        // Para los campos de texto del panel Git; en el terminal quedan desactivados.
        for (i, (title, sel, key)) in [(tr("menu.undo"), "undo:", "z"), (tr("menu.cut"), "cut:", "x")].enumerated() {
            edit.insertItem(NSMenuItem(title: title, action: Selector((sel)), keyEquivalent: key), at: i)
        }
        add(edit)
        let view = Self.menu(tr("menu.view"), [(tr("palette.title"), "command_palette"), nil, (tr("menu.bigger"), "increase_font_size"), (tr("menu.smaller"), "decrease_font_size"), (tr("menu.actual_size"), "reset_font_size"), nil,
                                        (tr("menu.top"), "scroll_to_top"), (tr("menu.bottom"), "scroll_to_bottom"), (tr("menu.page_up"), "scroll_page_up"), (tr("menu.page_down"), "scroll_page_down"), nil,
                                        (tr("menu.git_panel"), "toggle_git_panel"), nil, (tr("menu.clear"), "clear_screen"), (tr("menu.reset"), "reset"), nil, (tr("menu.full_screen"), "toggle_fullscreen")], c)
        add(view)
        add(Self.menu(tr("menu.panes"), [(tr("menu.next_pane"), "goto_split:next"), (tr("menu.previous_pane"), "goto_split:previous"), (tr("menu.left_pane"), "goto_split:left"), (tr("menu.right_pane"), "goto_split:right"),
                                  (tr("menu.upper_pane"), "goto_split:up"), (tr("menu.lower_pane"), "goto_split:down"), nil, (tr("menu.equalize"), "equalize_splits"), (tr("menu.zoom"), "toggle_split_zoom")], c))
        func nest(_ m: NSMenu, in parent: NSMenu, at i: Int) { let x = NSMenuItem(title: m.title, action: nil, keyEquivalent: ""); x.submenu = m; parent.insertItem(x, at: i) }
        nest(Self.menu(tr("menu.tabs"), [(tr("menu.tabs_top"), "tab_position:top"), (tr("menu.tabs_left"), "tab_position:left"), (tr("menu.tabs_right"), "tab_position:right"), nil, (tr("menu.group_manual"), "tab_groups:manual"), (tr("menu.group_repository"), "tab_groups:repository")], c), in: view, at: view.items.firstIndex { $0.representedObject as? String == "toggle_git_panel" }! + 1)
        let win = Self.menu(tr("menu.window"), [(tr("menu.next_tab"), "next_tab"), (tr("menu.previous_tab"), "previous_tab"), nil, (tr("menu.rename_tab"), "rename_tab"), (tr("tabs.pin"), "toggle_tab_pin"), (tr("menu.group_tab"), "new_tab_group"), (tr("tabs.leave_group"), "ungroup_tab"), nil], c)
        nest(Self.menu(tr("menu.tab_color"), TabColor.all.map { ($0.label, "tab_color:" + $0.id) } + [nil, (tr("tabs.no_color"), "tab_color:none")], c), in: win, at: 4)
        win.insertItem(NSMenuItem(title: tr("menu.minimize"), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m"), at: 0)
        add(win)
        NSApp.mainMenu = main; NSApp.windowsMenu = win
    }
}

extension AppDelegate {
    private func workspace(save: Bool) {
        let panel: NSSavePanel = save ? NSSavePanel() : NSOpenPanel()
        panel.title = save ? tr("workspace.save") : tr("workspace.open")
        if save { panel.nameFieldStringValue = "Workspace.antterm" }
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            if save { try saveWorkspace(to: url.path) }
            else { try openWorkspace(at: url.path) }
        } catch { alert(tr("workspace.error"), String(describing: error)) }
    }

    func saveWorkspace(to path: String) throws {
        let snapshot: [Workspace.Window] = windows.map { w in
            let tabs: [Workspace.Tab] = w.tabs.map { t in
                let panes = t.panes.map { SavedPane(directory: $0.directory, command: nil) }
                let entry = HistoryEntry(id: "", title: "", name: t.name, color: t.color, pinned: t.pinned,
                                         tabGroup: t.group, layout: t.layout, panes: panes, updated: 0,
                                         closed: nil, group: "", order: 0, byApp: false)
                return (t.panes.firstIndex { $0 === t.active } ?? 0, entry)
            }
            return (w.tabs.firstIndex { $0 === w.current } ?? 0, tabs)
        }
        try Workspace.save(snapshot, to: path)
    }

    func openWorkspace(at path: String) throws {
        for w in try Workspace.load(path) {
            var opened: [TerminalTab] = []
            do {
                for tab in w.tabs {
                    let t = try TerminalTab(entry: tab.entry, store: nil, config: config, activePane: tab.active)
                    opened.append(t)
                }
            } catch { opened.forEach { $0.shutdown() }; throw error }
            show(opened, from: current?.current)
            windows.last?.select(opened[w.selected])
        }
        tabsChanged()
    }
}
