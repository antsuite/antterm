import AppKit
import TerminalCore

extension TerminalView {
    static func text(_ t: Terminal, _ p: FilePlace) -> String { t.text(in: Selection(anchor: p.start, head: p.end)) }
    func setPlace(_ p: FilePlace?) {
        guard p != pointed else { return }
        pointed = p; placeKnown = false
        if placeFile != nil { placeFile = nil; scheduleFrame() }
        guard let p else { return }
        look(p) { [weak self] f in
            guard let self, pointed == p else { return }
            placeKnown = true; placeFile = f
            if f != nil { NSCursor.pointingHand.set(); scheduleFrame() }
        }
    }
    /// Mira en segundo plano si existe.
    func look(_ p: FilePlace, then: @escaping (String?) -> Void) {
        let go = { [weak self] in
            guard let self else { return }
            looking = true
            let dir = session.workingDirectory
            Self.files.async {
                let f = p.resolve(dir)
                DispatchQueue.main.async { [weak self] in
                    then(f)
                    guard let self else { return }
                    looking = false
                    if let n = nextLook { nextLook = nil; n() }
                }
            }
        }
        if looking { nextLook = go } else { go() }
    }
    func openFile(_ file: String, _ p: FilePlace) {
        let setting = config.editor, dir = p.directory ?? session.workingDirectory
        Self.files.async {
            let r = Editor.open(setting, file, line: p.line, column: p.column)
            DispatchQueue.main.async { [weak self] in
                switch r {
                case .opened: break
                case .inTerminal(let c): if let self { delegate?.terminal(self, run: c, in: dir) }
                case .failed(let why): AppDelegate.shared.alert(tr("terminal.file_not_opened"), why)
                }
            }
        }
    }
    /// La tarjeta de los errores que se recorren; nil si no hay ninguno.
    var errorCard: UInt32? { session.withTerminal { $0.errorCard(selectedCard ?? error?.card) } }
    func stepError(_ delta: Int) {
        guard let card = errorCard else { NSSound.beep(); return }
        let (found, texts) = session.withTerminal { t in let v = t.places(of: card); return (v, v.map { Self.text(t, $0) }) }
        let width = cols, turn = errorTurn, dir = session.workingDirectory
        errorQueue.async {
            let v = FilePlace.errors(found, dir)
            DispatchQueue.main.async { [weak self] in
                guard let self, cols == width, errorTurn == turn, session.withTerminal({ $0.stepCard(from: card, by: 0) }) != nil else { return }
                guard !v.isEmpty else { NSSound.beep(); return }
                let now = error.flatMap { e in e.card == card ? v.firstIndex { $0.file == e.file && $0.place.line == e.place.line } : nil }
                let next = v[now.map { ($0 + delta + v.count) % v.count } ?? (delta > 0 ? 0 : v.count - 1)]
                // El programa pudo borrar o repintar mientras tanto.
                guard let i = found.firstIndex(of: next.place), session.withTerminal({ Self.text($0, next.place) }) == texts[i] else { return }
                error = (card, next.place, next.file, texts[i])
                session.withTerminal { $0.selection = nil; $0.reveal(abs: next.place.start.line) }
                scheduleFrame()
            }
        }
    }
    /// Acciones del menú para el archivo bajo un punto. El menú no puede esperar: si el disco tarda, no salen.
    func fileItems(at p: NSPoint) -> [NSMenuItem] {
        let at = place(p)
        // Con el disco parado no se lanza otra consulta por cada clic.
        guard !menuLooking, (0..<cols * renderer.font.cellW).contains(at.x),
              let found = session.withTerminal({ t -> FilePlace? in if case .cell(let c) = t.hit(col: at.col, y: at.y) { t.place(at: c) } else { nil } }) else { return [] }
        final class Box: @unchecked Sendable { var file: String? }
        let box = Box(), done = DispatchSemaphore(value: 0), dir = session.workingDirectory
        menuLooking = true
        Self.files.async { box.file = found.resolve(dir); done.signal(); DispatchQueue.main.async { [weak self] in self?.menuLooking = false } }
        guard done.wait(timeout: .now() + 0.15) == .success, let file = box.file else { return [] }
        return [BlockItem(tr("terminal.open_in_editor")) { [weak self] in self?.openFile(file, found) },
                BlockItem(tr("terminal.copy_path")) { [weak self] in self?.copy(file) },
                BlockItem(tr("terminal.show_in_finder")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: file)]) }]
    }

    func open(_ u: URL) {
        // Un enlace OSC 8 puede apuntar a cualquier esquema; solo se abren los habituales.
        if ["http", "https", "mailto"].contains(u.scheme?.lowercased() ?? "") { NSWorkspace.shared.open(u) }
        else if u.isFileURL { NSWorkspace.shared.activateFileViewerSelecting([u]) } else { NSSound.beep() }
    }
}
