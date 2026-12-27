import AppKit
import SwiftUI
import TerminalCore

/// Lo que enseña la ventana de tareas. Lee en segundo plano.
final class TasksModel: ObservableObject {
    @Published var query = "" { didSet { if query != oldValue { sort() } } }
    @Published private(set) var rows: [ProjectTask] = []
    @Published var selected: String?
    @Published private(set) var isLoading = false
    @Published private(set) var isEmpty = false
    private(set) var directory = ""
    private var all: [ProjectTask] = [], turn = 0
    var launch: (ProjectTask, _ newTab: Bool) -> Void = { _, _ in }
    /// Las pruebas ponen la suya.
    var find: @Sendable (String) -> [ProjectTask] = ProjectTask.find

    var current: ProjectTask? { rows.first { $0.id == selected } }

    func load(_ dir: String) {
        // La lectura anterior de la misma carpeta sigue en marcha: un disco que no responde no acumula hilos.
        if isLoading, dir == directory { return }
        directory = dir; turn += 1; isLoading = true; isEmpty = false
        all = []; rows = []; selected = nil; query = ""
        DispatchQueue.global(qos: .userInitiated).async { [weak self, turn, find] in
            let found = find(dir)
            DispatchQueue.main.async {
                guard let self, self.turn == turn else { return }
                self.all = found; self.isLoading = false; self.isEmpty = found.isEmpty
                self.sort()
            }
        }
    }
    private func sort() {
        rows = ProjectTask.matching(all, query, recent: AppDelegate.shared.recentTasks)
        selected = rows.first?.id
    }
    func move(_ d: Int) {
        guard !rows.isEmpty else { return }
        let at = rows.firstIndex { $0.id == selected } ?? 0
        selected = rows[min(max(at + d, 0), rows.count - 1)].id
    }
    func run(newTab: Bool) { if let current { launch(current, newTab) } else { NSSound.beep() } }
}

final class TasksWindowController: NSWindowController {
    let model = TasksModel()
    private weak var origin: TerminalWindowController?
    private weak var pane: TerminalView?
    var target: TerminalWindowController? { origin.flatMap { o in AppDelegate.shared.windows.contains { $0 === o } ? o : nil } }

    init() {
        let w = TasksPanel(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400), styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
        super.init(window: w)
        w.isReleasedWhenClosed = false; w.isRestorable = false; w.tabbingMode = .disallowed
        w.contentMinSize = NSSize(width: 420, height: 240)
        w.model = model
        let host = NSHostingView(rootView: TasksView(m: model))
        host.sizingOptions = []; w.contentView = host
        w.setContentSize(NSSize(width: 600, height: 400))
        model.launch = { [weak self] t, newTab in
            guard let self else { return }
            // Los comandos llevan rutas desde esa carpeta: si ya no está, no valen.
            guard TerminalTab.existing(self.model.directory) != nil else { NSSound.beep(); self.model.load(self.model.directory); return }
            self.close()
            AppDelegate.shared.launch(t, in: self.model.directory, pane: self.pane, over: self.target, newTab: newTab)
        }
    }
    required init?(coder: NSCoder) { fatalError() }

    func show(over c: TerminalWindowController, pane: TerminalView, directory: String) {
        guard let w = window else { return }
        origin = c; self.pane = pane
        w.title = "Tareas de " + (directory as NSString).abbreviatingWithTildeInPath
        if !w.isVisible, let f = c.window?.frame {
            // Centrada sobre su ventana, algo más arriba, sin salirse de la pantalla.
            var at = NSPoint(x: f.midX - w.frame.width / 2, y: f.midY - w.frame.height / 2 + f.height * 0.1)
            if let s = c.window?.screen?.visibleFrame {
                at.x = min(max(at.x, s.minX), max(s.maxX - w.frame.width, s.minX)); at.y = min(max(at.y, s.minY), max(s.maxY - w.frame.height, s.minY))
            }
            w.setFrameOrigin(at)
        }
        model.load(directory)
        w.makeKeyAndOrderFront(nil)
    }
}

/// Las flechas e Intro funcionan también mientras se escribe en el buscador.
private final class TasksPanel: NSWindow {
    weak var model: TasksModel?
    private func handle(_ e: NSEvent) -> Bool {
        guard e.type == .keyDown, let model, (firstResponder as? NSTextView)?.hasMarkedText() != true else { return false }
        let mods = e.modifierFlags.intersection([.command, .shift, .option, .control])
        let onButton = firstResponder !== self && firstResponder is NSControl && !(firstResponder is NSTextView)
        switch (e.keyCode, mods) {
        case (125, []): model.move(1)
        case (126, []): model.move(-1)
        case (36, []) where !onButton, (76, []) where !onButton: if !e.isARepeat { model.run(newTab: false) }
        case (36, .command), (76, .command): if !e.isARepeat { model.run(newTab: true) }
        default: return false
        }
        return true
    }
    override func sendEvent(_ e: NSEvent) { if !handle(e) { super.sendEvent(e) } }
    /// ⌘Intro llega antes por aquí; si no, sería del menú, que pone la pantalla completa.
    override func performKeyEquivalent(with e: NSEvent) -> Bool { e.modifierFlags.contains(.command) && handle(e) || super.performKeyEquivalent(with: e) }
    override func cancelOperation(_ s: Any?) { if let model, !model.query.isEmpty { model.query = "" } else { close() } }
}

struct TasksView: View {
    @ObservedObject var m: TasksModel
    @FocusState private var searching: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField("Buscar una tarea", text: $m.query).textFieldStyle(.plain).focused($searching).accessibilityLabel("Buscar una tarea")
            }.padding(.horizontal, 12).frame(height: 38)
            Divider()
            if m.rows.isEmpty { message } else { list }
            Divider()
            HStack(spacing: 8) {
                Text(m.current?.text ?? "").font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                    .lineLimit(1).truncationMode(.middle).textSelection(.enabled).accessibilityLabel("Comando")
                Spacer(minLength: 8)
                Button("En otra pestaña") { m.run(newTab: true) }.help("⌘↩").disabled(m.current == nil)
                Button(m.current?.needsArguments == true ? "Escribir" : "Ejecutar") { m.run(newTab: false) }.help("↩").buttonStyle(.borderedProminent).disabled(m.current == nil)
            }.padding(10)
        }
        .font(.system(size: 13))
        .background(Color(nsColor: .windowBackgroundColor))
        .onAppear { searching = true }
        .onChange(of: m.isLoading) { _ in searching = true }
    }
    private var message: some View {
        VStack(spacing: 6) {
            Text(m.isLoading ? "Buscando…" : m.isEmpty ? "No hay tareas en esta carpeta" : "Nada coincide con la búsqueda")
            if m.isEmpty {
                Text("Se buscan en package.json, Makefile, justfile, Taskfile.yml, Cargo.toml, go.mod, Package.swift y composer.json.")
                    .font(.system(size: 11)).multilineTextAlignment(.center)
            }
        }
        .foregroundStyle(.secondary).padding(20).frame(maxWidth: .infinity, maxHeight: .infinity)
    }
    private var list: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 1) { ForEach(m.rows) { row($0).id($0.id) } }.padding(6)
            }
            .onChange(of: m.selected) { id in if let id { proxy.scrollTo(id) } }
        }
    }
    private func row(_ t: ProjectTask) -> some View {
        let on = m.selected == t.id
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(t.name + (t.needsArguments ? "…" : "")).lineLimit(1).layoutPriority(1)
            Text(t.detail).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 6)
            Text(t.source).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1).truncationMode(.head).layoutPriority(1)
        }
        .padding(.horizontal, 8).padding(.vertical, 6)
        .background(RoundedRectangle(cornerRadius: 6).fill(on ? Color.accentColor.opacity(0.25) : .clear))
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { m.selected = t.id; m.run(newTab: false) }
        .simultaneousGesture(TapGesture().onEnded { m.selected = t.id })
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { m.selected = t.id; m.run(newTab: false) }
    }
}
