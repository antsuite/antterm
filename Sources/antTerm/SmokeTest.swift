import AppKit
import os
import GitKit
import TerminalCore

/// Prueba de extremo a extremo dentro de la app real: ventana, NSEvent, PTY, Metal.
/// `antTerm --smoke-test <carpeta>` guarda capturas y sale con 0 o 1.
/// Usa un portapapeles privado para no tocar el del usuario.
final class SmokeTest {
    private let dir: String
    private var failures = 0
    /// Carpeta personal de los shells de la prueba: ni la del usuario, ni su historial, ni su caché.
    private let home = (realpath(NSTemporaryDirectory(), nil).map { p in defer { free(p) }; return String(cString: p) } ?? "/tmp") + "/ant-humo-casa-\(getpid())"
    init(_ d: String) { dir = d }

    func run() {
        let fm = FileManager.default
        try? fm.createDirectory(atPath: dir, withIntermediateDirectories: true)
        for (folder, branch) in [("tienda", "main"), ("proyectos/tienda-online", "feature/new_changes")] {
            let git = home + "/" + folder + "/.git"
            try? fm.createDirectory(atPath: git, withIntermediateDirectories: true)
            try? "ref: refs/heads/\(branch)\n".write(toFile: git + "/HEAD", atomically: true, encoding: .utf8)
        }
        try? "unset HISTFILE\nPS1='%1~ %# '\n".write(toFile: home + "/.zshrc", atomically: true, encoding: .utf8)
        setenv("HOME", home, 1)
        for k in ["ZDOTDIR", "HISTFILE", "ENV", "BASH_ENV", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"] { unsetenv(k) }
        setenv("ANTTERM_CONFIG", home + "/ajustes/config", 1)
        TerminalView.pasteboard = NSPasteboard(name: .init("dev.antterm.smoke"))
        // Desde el run loop y no desde GCD: la cola principal no es reentrante y `pump` debe poder vaciarla.
        RunLoop.main.perform { [self] in
            if Language.current == "en" { englishSteps() } else { steps() }
            TerminalView.pasteboard.releaseGlobally()
            print(failures == 0 ? "HUMO: OK" : "HUMO: \(failures) fallo(s)")
            fflush(stdout)
            AppDelegate.shared.tabs.flatMap(\.panes).forEach { $0.shutdown() }
            pump(0.2)
            try? fm.removeItem(atPath: home)
            exit(failures == 0 ? 0 : 1)
        }
    }

    private func pump(_ s: Double) { RunLoop.main.run(until: Date().addingTimeInterval(s)) }
    private func check(_ what: String, _ ok: Bool) {
        print("\(ok ? "✔" : "✘") \(what)"); if !ok { failures += 1; print(view.session.withTerminal { $0.screenText }) }
        fflush(stdout)
    }
    private func wait(_ what: String, _ timeout: Double = 6, _ c: () -> Bool) {
        let end = Date().addingTimeInterval(timeout)
        while !c() && Date() < end { pump(0.02) }
        check(what, c())
    }
    private var app: AppDelegate { .shared }
    private var win: TerminalWindowController { app.windows.last! }
    private var ctl: TerminalTab { win.current }
    private var view: TerminalView { ctl.active! }
    private func shows(_ s: String) -> Bool { view.session.withTerminal { $0.screenText.contains(s) } }

    private func key(_ chars: String, _ code: UInt16, _ mods: NSEvent.ModifierFlags = []) {
        let w = view.window!
        for t in [NSEvent.EventType.keyDown, .keyUp] {
            let e = NSEvent.keyEvent(with: t, location: .zero, modifierFlags: mods, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                     context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
            if t == .keyDown, !mods.isDisjoint(with: [.command, .control]), w.performKeyEquivalent(with: e) { continue }
            w.sendEvent(e)
        }
    }
    private func type(_ s: String) { view.insertText(s, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    private func run(_ s: String) { type(s); key("\r", 36) }
    /// `shift`: píxeles por debajo del centro de la fila.
    private func mouse(_ t: NSEvent.EventType, _ col: Int, _ row: Int, clicks: Int = 1, shift: Int = 0, mods: NSEvent.ModifierFlags = []) {
        let v = view, size = v.contentSize(cols: 1, rows: 1), px = v.config.paddingX, py = v.config.paddingY
        let p = NSPoint(x: px + (CGFloat(col) + 0.5) * (size.width - 2 * px), y: py + (CGFloat(row) + 0.5) * (size.height - 2 * py) + CGFloat(shift) / v.window!.backingScaleFactor)
        let e = NSEvent.mouseEvent(with: t, location: v.convert(p, to: nil), modifierFlags: mods, timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: v.window!.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
        if t == .mouseMoved { v.mouseMoved(with: e); return }
        // Si la app no está activa, macOS consume el primer clic para activarla: se entrega a la vista.
        if v.window!.isKeyWindow { v.window!.sendEvent(e); return }
        switch t {
        case .leftMouseDown: v.mouseDown(with: e)
        case .leftMouseDragged: v.mouseDragged(with: e)
        default: v.mouseUp(with: e)
        }
    }
    private func shot(_ name: String) {
        pump(0.1)
        guard let img = view.snapshot(), let png = NSBitmapImageRep(cgImage: img).representation(using: .png, properties: [:]) else { check("captura \(name)", false); return }
        try? png.write(to: URL(fileURLWithPath: dir + "/\(name).png"))
    }

    /// Fases de un gesto del trackpad y de su inercia, con los valores de CGScrollPhase y CGMomentumScrollPhase.
    private enum Phase { case none, moved, ended, cancelled, momentum, momentumEnded }
    /// Rueda de ratón (por pasos) o trackpad (por píxeles). No sale de la app.
    @discardableResult private func wheel(_ n: Int32, precise: Bool, _ phase: Phase = .none) -> CGFloat {
        guard let c = CGEvent(scrollWheelEvent2Source: nil, units: precise ? .pixel : .line, wheelCount: 1, wheel1: n, wheel2: 0, wheel3: 0) else { check("evento de rueda", false); return 0 }
        let (gesture, momentum): (Int64, Int64) = switch phase {
        case .none: (0, 0)
        case .moved: (2, 0)
        case .ended: (4, 0)
        case .cancelled: (8, 0)
        case .momentum: (0, 2)
        case .momentumEnded: (0, 3)
        }
        c.setIntegerValueField(.scrollWheelEventScrollPhase, value: gesture); c.setIntegerValueField(.scrollWheelEventMomentumPhase, value: momentum)
        guard let e = NSEvent(cgEvent: c), e.hasPreciseScrollingDeltas == precise, e.phase.isEmpty == (gesture == 0), e.momentumPhase.isEmpty == (momentum == 0) else { check("evento de rueda", false); return 0 }
        view.scrollWheel(with: e)
        return e.scrollingDeltaY
    }

    /// Un roce del trackpad al final no puede dejar de seguir la salida.
    private func followSteps() {
        let v = view, row = Int32(CGFloat(v.renderer.font.cellH) / v.window!.backingScaleFactor)
        func atBottom() -> Bool { v.session.withTerminal { $0.atBottom } }
        func feed(_ n: Int) { v.session.withTerminal { t in t.feed((0..<n).map { "\r\nnueva \($0)" }.joined()) } }
        func top() -> RowSpot? { v.session.withTerminal { $0.layout().rows.first } }
        for (name, end) in [("gesto", Phase.ended), ("gesto cancelado", .cancelled), ("inercia", .momentumEnded)] {
            v.session.withTerminal { $0.scrollToBottom() }
            wheel(2, precise: true, end == .momentumEnded ? .momentum : .moved); let moved = !atBottom()
            wheel(0, precise: true, end); pump(0.4); feed(20)
            check("un roce vuelve al final (\(name))", moved && atBottom() && shows("nueva 19"))
        }
        // Entre el gesto y su inercia no hay salto.
        wheel(2, precise: true, .moved); wheel(0, precise: true, .ended); let before = top()
        pump(0.03); let kept = top() == before
        wheel(row * 3, precise: true, .momentum); wheel(0, precise: true, .momentumEnded); let after = top()
        pump(0.4)
        check("la inercia sigue desde donde quedó el gesto", kept && !atBottom() && top() == after)
        v.session.withTerminal { $0.scrollToBottom() }
        wheel(row * 2, precise: true, .moved); wheel(0, precise: true, .ended); pump(0.4)
        check("más de una fila se queda", !atBottom())
        let middle = top(); wheel(2, precise: true, .moved); let shifted = top(); wheel(0, precise: true, .ended); pump(0.4)
        check("un roce en medio del historial se queda", shifted != middle && top() == shifted)

        // Subir despacio mientras llega salida.
        v.session.withTerminal { $0.scrollToBottom() }
        wheel(2, precise: true, .moved); let held = top()
        for _ in 0..<5 { feed(3); pump(0.08) }
        check("la salida no mueve la vista durante el gesto", held != nil && top() == held && !atBottom())
        wheel(0, precise: true, .ended); pump(0.4)
        check("un roce mientras llega salida vuelve al final", atBottom())
        wheel(row * 2, precise: true, .moved); feed(40); wheel(0, precise: true, .ended); pump(0.4)
        check("dos filas con la misma salida se quedan", !atBottom())
        v.session.withTerminal { $0.scrollToBottom() }
        wheel(2, precise: true, .moved); feed(40); wheel(0, precise: true, .ended)
        v.session.withTerminal { $0.reveal(abs: $0.viewTopAbs + 1) }; pump(0.4)
        check("ir a una línea tras un roce se queda", !atBottom())
        v.session.withTerminal { $0.scrollToBottom() }
        wheel(2, precise: true, .moved); wheel(0, precise: true, .ended); feed(3); pump(0.4)
        check("salida justo después de un roce", atBottom())
        // Leer hacia abajo lo que llegó: ni la rueda por pasos, ni las páginas, ni el trackpad se lo saltan.
        func line() -> Int { v.session.withTerminal { $0.viewTopAbs } }
        v.session.withTerminal { $0.scrollToBottom() }; var from = line()
        wheel(1, precise: false); feed(200); for _ in 0..<3 { wheel(-1, precise: false) }; pump(0.4)
        check("la rueda por pasos lee hacia abajo", (1..<60).contains(line() - from) && !atBottom())
        v.session.withTerminal { $0.scrollToBottom() }; from = line()
        app.perform("scroll_page_up"); feed(200); app.perform("scroll_page_down"); app.perform("scroll_page_down")
        check("las páginas leen hacia abajo", line() - from == v.rows - 1 && !atBottom())
        v.session.withTerminal { $0.scrollToBottom() }; from = line()
        wheel(row * 3, precise: true, .moved); feed(200); wheel(-row * 10, precise: true, .moved); wheel(0, precise: true, .ended); pump(0.4)
        check("el trackpad lee hacia abajo", (1..<60).contains(line() - from) && !atBottom())

        // Con el botón pulsado la vista no se mueve bajo el puntero.
        for (name, output, drag, follows) in [("clic", 40, false, true), ("arrastre con salida", 40, true, false), ("arrastre sin salida", 0, true, true)] {
            v.session.withTerminal { $0.scrollToBottom() }
            wheel(2, precise: true, .moved); feed(output); wheel(0, precise: true, .ended)
            let still = top(), rows = v.session.withTerminal { $0.layout().rows }
            mouse(.leftMouseDown, 2, 4); pump(0.4); let held = top() == still
            if drag { mouse(.leftMouseDragged, 6, 5) }
            let s = v.session.withTerminal { $0.selection }
            // Desplazar con dos dedos sin soltar. (La fila 0 está cortada: en la 4 de la rejilla se ve la 5.)
            wheel(2, precise: true, .moved); wheel(-2, precise: true, .momentum); wheel(0, precise: true, .momentumEnded); pump(0.3)
            let kept = top() == still
            mouse(.leftMouseUp, drag ? 6 : 2, drag ? 5 : 4); pump(NSEvent.doubleClickInterval + 0.2)
            check("la vista espera al botón (\(name))", still != nil && held && kept && atBottom() == follows
                  && (drag ? s?.start.line == rows[5].line && s?.end.line == rows[6].line : s == nil))
        }
        v.session.withTerminal { $0.selection = nil; $0.scrollToBottom() }
        // Tras un clic se espera por si viene otro: el texto no se mueve entre los dos.
        wheel(2, precise: true, .moved); wheel(0, precise: true, .ended)
        mouse(.leftMouseDown, 2, 4); mouse(.leftMouseUp, 2, 4); pump(NSEvent.doubleClickInterval * 0.6); let waiting = !atBottom()
        pump(NSEvent.doubleClickInterval * 0.4 + 0.2); check("tras un clic se espera el doble clic", waiting && atBottom())
        // Soltar un botón que no estaba seleccionando no convierte el roce en lectura.
        v.session.withTerminal { $0.selection = $0.wordSelection(at: GridPoint(line: $0.viewTopAbs, col: 0)) }
        wheel(2, precise: true, .moved); feed(40); wheel(0, precise: true, .ended)
        mouse(.leftMouseUp, 2, 4); pump(NSEvent.doubleClickInterval + 0.2)
        check("soltar sin haber empezado a seleccionar", atBottom())
        // Un arrastre que acaba con otro botón pulsado para el programa también termina.
        v.session.withTerminal { $0.selection = nil; $0.scrollToBottom(); $0.feed("\u{1b}[?1000h") }
        mouse(.leftMouseDown, 2, 4, mods: .shift)
        let right = NSEvent.mouseEvent(with: .rightMouseDown, location: v.convert(NSPoint(x: 40, y: 40), to: nil), modifierFlags: [], timestamp: 0, windowNumber: v.window!.windowNumber,
                                       context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        v.rightMouseDown(with: right); mouse(.leftMouseUp, 2, 4); v.session.withTerminal { $0.feed("\u{1b}[?1000l") }
        wheel(2, precise: true, .moved); wheel(0, precise: true, .ended); pump(0.4)
        check("el arrastre termina aunque suelte otro botón", atBottom())
        key("\u{3}", 8, .control); pump(0.2) // el shell recibió el clic como si fuera texto
        v.session.withTerminal { $0.selection = nil; $0.scrollToBottom() }

        // Quien se mueve de otra forma antes de la comprobación, se queda donde fue.
        wheel(2, precise: true, .moved); wheel(0, precise: true, .ended); app.perform("scroll_page_up"); pump(0.4)
        check("subir una página tras un roce", !atBottom())

        // Ratones que mandan píxeles sin fases.
        v.session.withTerminal { $0.scrollToBottom() }
        for _ in 0..<3 { wheel(2, precise: true); pump(0.03) }
        let slow = !atBottom(); pump(0.4)
        check("sin fases tampoco se queda a medias", slow && atBottom())
        for _ in 0..<Int(row) { wheel(2, precise: true); pump(0.02) }
        pump(0.4)
        check("sin fases se puede subir despacio", !atBottom())

        // Texto en composición
        view.setMarkedText("´", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        check("componer texto vuelve al final", atBottom())
        view.unmarkText()
        run("clear")
    }

    /// Con filas a medias, lo dibujado es lo mismo corrido unos píxeles y no sale de la rejilla.
    private func partialSteps() {
        run("clear; for i in {1..90}; do print -P \"%K{$((i % 7))}fila $i%k ├─┼─╮ ┃█▓▒░ ⣿ 日本 😀 %Uágjpq%u https://x.org/$i\"; done")
        wait("filas variadas") { shows("fila 90") }
        let v = view, font = v.renderer.font, ch = font.cellH, top = Int((v.config.paddingY * v.window!.backingScaleFactor).rounded())
        let area = v.rows * ch, left = Int((v.config.paddingX * v.window!.backingScaleFactor).rounded()), k = ch / 3
        func rows() -> [RowSpot] { v.session.withTerminal { $0.layout().rows } }
        func pixels() -> (data: [UInt8], line: Int, height: Int) {
            guard let i = v.snapshot(), let d = i.dataProvider?.data else { check("captura", false); return ([], 0, 0) }
            return ([UInt8](d as Data), i.bytesPerRow, i.height)
        }
        app.perform("start_search"); pump(0.1)
        (v.window?.firstResponder as? NSTextView)?.insertText("fila 40", replacementRange: NSRange(location: NSNotFound, length: 0)); pump(0.2)
        mouse(.leftMouseDown, 4, 5); mouse(.leftMouseDragged, 20, 8); mouse(.leftMouseUp, 20, 8)
        let before = rows(), a = pixels()
        let moved = Int(wheel(Int32(CGFloat(k) / v.window!.backingScaleFactor), precise: true) * v.window!.backingScaleFactor)
        let b = pixels()
        check("el trackpad mueve \(moved) píxeles", moved > 0 && moved < ch && rows().count == v.rows + 1 && rows()[1].line == before[0].line && rows()[1].y == moved)
        shot("4-parcial")
        v.session.withTerminal { $0.scroll(px: ch - moved) }
        let c = pixels()
        func same(_ y: Int, _ o: (data: [UInt8], line: Int, height: Int), _ at: Int) -> Bool {
            let x = left * 4..<(left + v.cols * font.cellW) * 4
            return b.data[(y * b.line + x.lowerBound)..<(y * b.line + x.upperBound)] == o.data[(at * o.line + x.lowerBound)..<(at * o.line + x.upperBound)]
        }
        check("selección, búsqueda, marcos y texto se corren enteros", (top + moved + font.pad..<top + area - font.pad).allSatisfy { same($0, a, $0 - moved) })
        check("se ve el final de la fila cortada arriba", (top..<top + moved).allSatisfy { same($0, c, $0 + ch - moved) })
        check("nada sobre los márgenes", (Array(0..<top) + Array(top + area..<b.height)).allSatisfy { y in
            stride(from: y * b.line, to: (y + 1) * b.line, by: 4).allSatisfy { b.data[$0..<($0 + 4)] == b.data[0..<4] }
        })
        v.endSearch()

        // Un punto lleva a la fila que se ve ahí, en sus dos bordes.
        v.session.withTerminal { $0.scroll(px: moved) }
        let r = rows()[5], mid = r.y + ch / 2 - (4 * ch + ch / 2) // centro de la sexta fila visible respecto a la quinta de la rejilla
        for d in [mid - ch / 2 + 1, mid + ch / 2 - 2] {
            mouse(.leftMouseDown, 2, 4, clicks: 3, shift: d); mouse(.leftMouseUp, 2, 4, clicks: 3, shift: d)
            check("clic en una fila a medias", v.session.withTerminal { $0.selection?.start.line == r.line && $0.selection?.end.line == r.line })
        }
        let line = rows()[0]
        let steps = Int(wheel(2, precise: false) * 3), now = rows()[0]
        check("la rueda por pasos conserva su distancia", steps > 0 && now.line == line.line - steps && now.y == line.y)
        while v.session.withTerminal({ !$0.atBottom }) && wheel(-400, precise: true) != 0 {}
        check("el trackpad vuelve al final", v.session.withTerminal { $0.viewOffset == 0 && $0.layout().cursor != nil })
    }

    // MARK: Tarjetas

    private func layout() -> Layout { view.session.withTerminal { $0.layout() } }
    private func header(_ id: UInt32) -> String { view.session.withTerminal { $0.cardHeader(id, buttons: false)?.cells.map(\.text).joined() ?? "" } }
    /// Tarjetas a la vista con cabecera.
    private func done() -> [Frame] { layout().frames.filter { $0.header != nil && $0.state == .done } }
    /// Ratón en una columna y altura de la rejilla, en píxeles.
    private func mouse(_ t: NSEvent.EventType, col: Int, y: Int, mods: NSEvent.ModifierFlags = []) { mouse(t, col, 0, shift: y - view.renderer.font.cellH / 2, mods: mods) }
    /// Pulsa un botón de una tarjeta como lo haría el usuario: primero pasa por encima.
    private func press(_ action: CardAction, _ card: Frame, clicks: Int = 1) {
        let y = card.header! + view.renderer.font.cellH / 2
        mouse(.mouseMoved, col: 1, y: y)
        guard let b = view.session.withTerminal({ $0.cardHeader(card.card, buttons: true) })?.buttons.first(where: { $0.action == action }) else { check("botón \(action)", false); return }
        mouse(.mouseMoved, col: b.from + 1, y: y)
        for n in 1...clicks { for t in [NSEvent.EventType.leftMouseDown, .leftMouseUp] { mouse(t, b.from + 1, 0, clicks: n, shift: y - view.renderer.font.cellH / 2) } }
    }
    /// Color dibujado en un punto de la vista, en píxeles.
    private func pixel(_ x: Int, _ y: Int) -> UInt32 {
        guard let i = view.snapshot(), let d = i.dataProvider?.data, let p = CFDataGetBytePtr(d) else { return 0 }
        let at = y * i.bytesPerRow + x * 4
        return UInt32(p[at + 2]) << 16 | UInt32(p[at + 1]) << 8 | UInt32(p[at])
    }
    private var pad: (x: Int, y: Int) { let s = view.window!.backingScaleFactor; return (Int((view.config.paddingX * s).rounded()), Int((view.config.paddingY * s).rounded())) }
    private func side(_ c: Frame) -> UInt32 { pixel(pad.x * 3 / 8, pad.y + (max(0, c.top) + c.bottom) / 2) }
    private func copied() -> String? { TerminalView.pasteboard.string(forType: .string) }
    private func ready(_ n: Int, _ what: String) {
        let before = failures
        wait(what) { let f = layout().frames; return f.last?.state == .writing && f.count == n }
        if failures > before { print("  se esperaban \(n) tarjetas: \(layout().frames)") }
    }
    private func settings(_ extra: String = "") -> Config {
        Config.parse("working-directory = \(home)/tienda\nwindow-width = 90\nwindow-height = 28\ncursor-style-blink = false\nconfirm-close-surface = false\ngit-panel = hidden\n" + extra)
    }

    private func cardSteps() {
        app.reload(settings()); app.perform("new_window"); pump(0.2)
        let v = view, ch = v.renderer.font.cellH, red = v.session.withTerminal { $0.colors.palette[1] }, accent = v.session.withTerminal { $0.colors.cursor! }
        ready(1, "el shell integrado empieza una tarjeta")
        run("cd ~/tienda"); ready(2, "entra en la carpeta"); run("clear"); ready(1, "clear deja el panel limpio")
        check("los scripts van a la caché temporal", access(home + "/Library/Caches/antterm/zsh/.zshenv", R_OK) == 0)
        check("la que se escribe, con acento", side(layout().frames[0]) == accent)
        run("stty size"); ready(2, "comando correcto")
        check("el tamaño del programa no cambia", shows("28 90") && v.rows == 28 && v.cols == 90)
        check("cabecera con carpeta y rama", header(done()[0].card).hasPrefix("~/tienda · main"))
        run("print 'FAIL carrito.test.ts\\n1 failed, 34 passed'; (exit 3)"); ready(3, "comando fallido")
        let failed = done()[1]
        check("tarjeta fallida en rojo", side(failed) == red && side(done()[0]) != red && header(failed.card).contains("Error 3"))
        shot("11-tarjetas")

        func menu(_ y: Int) -> [NSMenuItem] {
            let p = NSPoint(x: 60, y: v.config.paddingY + CGFloat(y) / v.window!.backingScaleFactor)
            let e = NSEvent.mouseEvent(with: .rightMouseDown, location: v.convert(p, to: nil), modifierFlags: [], timestamp: 0, windowNumber: v.window!.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
            return v.menu(for: e)?.items ?? []
        }
        // Botones
        press(.copyOutput, failed); check("copiar salida", copied() == "FAIL carrito.test.ts\n1 failed, 34 passed")
        shot("12-tarjetas-botones")
        press(.copyCommand, done()[0]); check("copiar comando", copied() == "stty size")
        let count = layout().frames.count
        press(.repeat, done()[0], clicks: 2); wait("repetir escribe el comando una vez, aunque sea un doble clic") { v.session.withTerminal { $0.rowText($0.cursorY).hasSuffix("% stty size") } }
        pump(0.3); check("repetir no ejecuta", layout().frames.count == count && layout().frames.last?.state == .writing)
        func buttons(_ id: UInt32) -> [Button] { v.session.withTerminal { $0.cardHeader(id, buttons: true)?.buttons ?? [] } }
        func offers(_ id: UInt32) -> Bool { buttons(id).contains { $0.action == .repeat && $0.enabled } }
        check("con algo escrito no se puede repetir", v.session.withTerminal { !$0.canRepeat(done0($0)) } && !offers(done()[0].card))
        // Sin mover el ratón, el botón sigue debajo: otro clic, ya sin contar como doble, no hace otra cosa.
        let still = buttons(done()[0].card).first { $0.action == .repeat }!.from + 1, height = done()[0].header! + 2
        TerminalView.pasteboard.clearContents(); let line = v.session.withTerminal { $0.rowText($0.cursorY) }
        for t in [NSEvent.EventType.leftMouseDown, .leftMouseUp] { mouse(t, still, 0, shift: height) }
        pump(0.3); check("un segundo clic tras Repetir no hace nada", copied() == nil && v.session.withTerminal { $0.rowText($0.cursorY) == line && $0.selection == nil } && layout().frames.count == count)
        check("sobre un botón desactivado no sale la mano", !v.hasHandCursor)
        shot("33-tarjetas-repetir-desactivado")
        key("\u{15}", 32, .control); pump(0.2)
        mouse(.mouseMoved, col: 1, y: 27 * ch)

        // Los botones no se mueven cuando el comando acaba, ni al fallar.
        for (command, end) in [("sleep 0.6", "s"), ("sleep 0.6; (exit 3)", "Error 3")] {
            run("clear"); ready(1, "limpio para «\(command)»"); run(command); wait("en marcha «\(command)»") { layout().frames.last?.state == .running }
            let card = layout().frames.last!.card, places = buttons(card).map { [$0.from, $0.to] }
            ready(2, "acaba «\(command)»")
            check("los botones siguen en su sitio tras «\(command)»", places.count == 3 && buttons(card).map { [$0.from, $0.to] } == places && header(card).contains(end) && header(card).hasSuffix(" s"))
        }
        // La mano se quita si el botón se va de debajo del ratón.
        let copy = buttons(done()[0].card)[0]
        mouse(.mouseMoved, col: copy.from + 1, y: done()[0].header! + ch / 2); check("la mano sobre un botón", v.hasHandCursor)
        v.session.write("clear\r"); ready(1, "limpio sin mover el ratón"); wait("la mano se quita sola") { !v.hasHandCursor }
        run("stty size"); ready(2, "comando correcto otra vez"); run("print 'FAIL carrito.test.ts\\n1 failed, 34 passed'; (exit 3)"); ready(3, "comando fallido otra vez")

        // Teclado
        let failed2 = done()[1]; key("\u{F700}", 126, [.command, .function])
        check("⌘↑ selecciona", v.selectedCard == failed2.card && side(failed2) == accent)
        check("solo la seleccionada lleva el acento", side(layout().frames.last!) != accent)
        shot("13-tarjetas-seleccionada")
        key("\u{F700}", 126, [.command, .function]); check("otra vez ⌘↑, la anterior", v.selectedCard == done()[0].card)
        TerminalView.pasteboard.clearContents(); key("\u{F701}", 125, [.command, .function]); key("c", 8, .command)
        check("⌘C copia la salida de la seleccionada", copied() == "FAIL carrito.test.ts\n1 failed, 34 passed")
        key("\u{1b}", 53); check("Escape la quita", v.selectedCard == nil && side(failed2) == red && side(layout().frames.last!) == accent)
        key("\u{F700}", 126, [.command, .function]); type("x"); check("escribir la quita", v.selectedCard == nil); key("\u{15}", 32, .control)
        run("clear; cat -v"); pump(0.4)
        key("\u{F700}", 126, [.command, .function]); let had = v.selectedCard != nil
        key("\u{1b}", 53); type("a"); key("\u{1b}", 53); type("b"); key("\r", 36)
        wait("solo el segundo Escape llega al programa") { had && shows("\na^[b\n") }
        key("\u{4}", 2, .control); pump(0.3)

        // Repetir varias líneas: con pegado delimitado se escribe entero y sin él no se ofrece.
        run("clear"); ready(1, "clear en otro momento")
        check("clear alinea arriba", layout().rows.first?.y == 0 && layout().scroll == nil)
        v.session.paste("echo uno\necho dos"); pump(0.2); key("\r", 36); ready(2, "comando de varias líneas")
        let lines = done()[0]
        press(.repeat, lines); pump(0.4)
        check("repetir varias líneas no ejecuta", layout().frames.count == 2 && v.session.withTerminal { $0.screenText.components(separatedBy: "echo dos").count == 3 })
        key("\u{3}", 8, .control); pump(0.2); run("unset zle_bracketed_paste; echo ya"); ready(3, "sin pegado delimitado")
        check("sin pegado delimitado no se repiten varias líneas", v.session.withTerminal { !$0.modes.bracketedPaste && !$0.canRepeat(lines.card) && $0.canRepeat(done0($0, last: true)) })
        check("ni se ofrecen", !offers(lines.card) && offers(done()[1].card))
        check("el menú dice por qué", menu(lines.header! + 4).first { $0.title == "Repetir" }.map { $0.action == nil && $0.toolTip == "Este shell ejecutaría cada línea al escribirla" } == true)
        run("autoload -Uz bracketed-paste-magic; zle_bracketed_paste=($'\\e[?2004h' $'\\e[?2004l'); clear"); ready(1, "limpio otra vez")

        // Ratón y selección
        run("echo uno dos"); ready(2, "una tarjeta"); run("echo tres cuatro"); ready(3, "dos tarjetas")
        let (a, b) = (done()[0], done()[1]), rows = layout().rows
        func row(_ s: String) -> RowSpot { let t = v.session.withTerminal { t in layout(t).rows.first { r in t.line(abs: r.line)!.cells.map(\.text).joined().hasPrefix(s) } }; return t ?? rows[0] }
        let one = row("uno dos"), two = row("tres cuatro")
        mouse(.leftMouseDown, col: 4, y: one.y + ch / 2); mouse(.leftMouseDragged, col: 3, y: two.y + ch / 2); mouse(.leftMouseUp, col: 3, y: two.y + ch / 2)
        key("c", 8, .command); check("selección entre dos tarjetas sin cabeceras", copied() == "dos\necho tres cuatro\ntres")
        shot("14-tarjetas-seleccion")
        let first = rows.first { $0.from > 0 }!
        mouse(.mouseMoved, col: 6, y: first.y + ch / 2)
        for (t, n) in [(NSEvent.EventType.leftMouseDown, 2), (.leftMouseUp, 2)] { mouse(t, 6, 0, clicks: n, shift: first.y) }
        check("clic en la celda correcta bajo una cabecera", v.session.withTerminal { $0.selectedText } == "uno")
        mouse(.leftMouseDown, col: 5, y: first.y + ch / 2, mods: .option); mouse(.leftMouseDragged, col: 6, y: one.y + ch / 2, mods: .option); mouse(.leftMouseUp, col: 6, y: one.y + ch / 2, mods: .option)
        check("rectángulo sobre el comando corrido", v.session.withTerminal { $0.selectedText } == "un\nos")
        shot("15-tarjetas-rectangulo")
        mouse(.leftMouseDown, col: 20, y: one.y + ch / 2, mods: .option); mouse(.leftMouseDragged, col: 15, y: first.y + ch / 2, mods: .option); mouse(.leftMouseUp, col: 15, y: first.y + ch / 2, mods: .option)
        check("el rectángulo sigue al ratón más allá del comando", v.session.withTerminal { t in t.selection.flatMap { t.columns(of: $0, line: first.line) } } == first.from + 15...first.from + 20)
        mouse(.leftMouseDown, col: 40, y: 27 * ch); mouse(.leftMouseUp, col: 40, y: 27 * ch)

        // Menú contextual
        let items = menu(a.header! + 4).map(\.title)
        check("el menú ofrece las acciones de la tarjeta", ["Copiar comando", "Copiar salida", "Copiar todo", "Repetir"].allSatisfy(items.contains))
        // El menú pudo abrirse antes de escribir algo.
        let again = menu(a.header! + 4).first { $0.title == "Repetir" }!, prompt = { v.session.withTerminal { $0.rowText($0.cursorY) } }
        type("x"); wait("algo escrito") { prompt().hasSuffix("% x") }
        _ = NSApp.sendAction(again.action!, to: again.target, from: again); pump(0.3)
        check("repetir desde un menú viejo no añade nada", prompt().hasSuffix("% x"))
        key("\u{15}", 32, .control); wait("línea vacía") { prompt().hasSuffix("%") }
        _ = NSApp.sendAction(again.action!, to: again.target, from: again); wait("repetir desde el menú") { prompt().hasSuffix("% echo uno dos") }
        pump(0.3); check("sin ejecutar", layout().frames.count == 3)
        key("\u{15}", 32, .control); pump(0.2)
        check("y no fuera de ellas", !menu(27 * ch).map(\.title).contains("Copiar todo"))
        if let i = menu(b.header! + 4).first(where: { $0.title == "Copiar todo" }) { NSApp.sendAction(i.action!, to: i.target, from: i) }
        check("copiar todo", copied() == "echo tres cuatro\ntres cuatro")

        // Si puede faltar salida, no se ofrece copiarla.
        run("clear"); ready(1, "limpio"); run("print parte; print -n \"\\e]133;L;k=$_ant_key\\a\""); ready(2, "tarjeta incompleta")
        let part = done()[0], options = menu(part.header! + 4)
        check("salida incompleta: ni botón ni menú para copiarla", part.incomplete && buttons(part.card).map(\.enabled) == [true, false, true]
              && ["Copiar salida", "Copiar todo"].allSatisfy { n in options.contains { $0.title == n && $0.action == nil && $0.toolTip == "Falta parte de la salida" } })

        // Lectores de pantalla y búsqueda
        check("los lectores reciben las cabeceras", (v.accessibilityValue() as? String)?.contains("~/tienda · main") == true)
        run("clear; seq 1 200"); ready(2, "tarjeta larga")
        app.perform("start_search"); pump(0.1)
        (v.window?.firstResponder as? NSTextView)?.insertText("137", replacementRange: NSRange(location: NSNotFound, length: 0)); pump(0.2)
        check("buscar dentro de una tarjeta", layout().rows.contains { r in v.session.withTerminal { $0.line(abs: r.line)!.cells.map(\.text).joined().hasPrefix("137") } })
        shot("16-tarjetas-busqueda"); v.endSearch()

        // Cabecera cortada: nada sobre el margen, salvo el marco.
        key("\u{F700}", 126, [.command, .function]); let cut = v.selectedCard; key("\u{1b}", 53)
        v.session.withTerminal { $0.scroll(px: -ch * 2 / 3) }
        let f = layout().frames.first { $0.card == cut }
        check("cabecera cortada arriba", f?.header.map { $0 < 0 } == true && (pad.x..<pad.x + 20 * v.renderer.font.cellW).allSatisfy { pixel($0, pad.y - 1) == v.backgroundColor })
        shot("17-tarjetas-cortada"); app.perform("scroll_to_bottom")
        // Con un botón pulsado, la vista tampoco vuelve al final tras un roce.
        run("stty size"); wait("tarjeta corta tras la larga") { layout().frames.last?.state == .writing && done().last.map { c in v.session.withTerminal { $0.cardText(c.card, .copyCommand) } } == "stty size" }
        wheel(2, precise: true, .moved)
        if let card = done().last, let b = buttons(card.card).first, let y = card.header {
            let still = layout().rows.first
            mouse(.mouseMoved, col: b.from + 1, y: y + ch / 2); wheel(0, precise: true, .ended); mouse(.leftMouseDown, b.from + 1, 0, shift: y); pump(0.5)
            let held = layout().rows.first == still
            mouse(.leftMouseUp, 1, 0, shift: y + 3 * ch); pump(NSEvent.doubleClickInterval + 0.2)
            check("la vista espera al botón de una tarjeta", held && v.session.withTerminal { $0.atBottom })
        } else { check("botón de la tarjeta corta", false) }
        // Con historial y poco texto, el cursor no está donde diría su fila.
        run("print -n '\\e[H\\e[2J'; echo poco"); wait("pantalla borrada con historial") { layout().frames.last?.state == .writing && v.session.withTerminal { $0.cursorY < 5 && $0.scrollbackCount > 100 } }
        let place = v.firstRect(forCharacterRange: NSRange(), actualRange: nil)
        v.session.withTerminal { $0.scroll(px: ch * 40) }
        check("el método de entrada, donde estará el cursor", layout().cursor == nil && v.firstRect(forCharacterRange: NSRange(), actualRange: nil) == place)
        app.perform("scroll_to_bottom")

        // En marcha: el tiempo se mueve solo.
        run("clear; print compilando; sleep 3.4; print listo"); pump(1.3); let early = layout().frames.last.map { header($0.card) } ?? ""
        shot("18-tarjetas-en-marcha")
        pump(1); check("el tiempo avanza en marcha", early.hasSuffix(" 1 s") && layout().frames.last.map { header($0.card).hasSuffix(" 2 s") } == true && v.isTicking)
        ready(2, "termina"); wait("sin temporizador en reposo") { !v.isTicking }

        // Pantalla alternativa
        run("vim -u NONE -i NONE -n /etc/zshrc"); wait("vim ocupa todo") { v.session.withTerminal { $0.isAlt } && layout().frames.isEmpty && layout().rows.count == 28 }
        // ⌘↓ y ⌘↑ mueven el cursor, como sin tarjetas.
        let vimRow = { v.session.withTerminal { $0.cursorY } }
        pump(0.3); key("\u{F701}", 125, [.command, .function]); wait("⌘↓ llega a vim") { vimRow() == 1 }; key("\u{F700}", 126, [.command, .function]); wait("⌘↑ llega a vim") { vimRow() == 0 }
        run(":q!"); wait("al salir vuelven las tarjetas") { layout().frames.count == 3 }

        // Aspecto en otras condiciones. El contenido es siempre el mismo.
        func scene() { for (i, s) in ["clear", "stty size", "ls /nada", "print 'una línea\\notra línea'", "(exit 130)"].enumerated() { run(s); ready(i + 1, "escena: \(s)") } }
        run("clear"); ready(1, "limpio")
        app.reload(settings("theme = ant-light")); scene()
        mouse(.mouseMoved, col: 1, y: done()[2].header! + 4); shot("19-tarjetas-claro")
        key("\u{F700}", 126, [.command, .function]); shot("20-tarjetas-claro-seleccionada"); key("\u{1b}", 53)
        app.reload(settings("window-padding-x = 0\nwindow-padding-y = 0")); pump(0.2); run("clear"); ready(1, "limpio"); scene()
        check("ventana sin márgenes", layout().frames.count == 5 && pixel(0, layout().frames[1].top - Int(CardLook.reach * v.window!.backingScaleFactor)) == red)
        shot("21-tarjetas-sin-margenes")
        run("seq 40"); pump(0.4); shot("22-tarjetas-sin-margenes-llena")
        app.reload(settings()); run("PS1='%K{4}%F{0} %~ %K{2} main %k%f '; clear"); ready(1, "prompt con fondo"); scene(); type("npm run dev"); pump(0.2); shot("23-tarjetas-prompt-con-fondo")
        key("\u{15}", 32, .control); run("PS1='%1~ %# '; clear"); ready(1, "limpio")
        var w = v.window!.frame; let wide = w; w.size.width = 300; v.window!.setFrame(w, display: true); pump(0.3)
        scene(); mouse(.mouseMoved, col: 1, y: done()[1].header! + 4); shot("24-tarjetas-estrecha")
        v.window!.setFrame(wide, display: true); pump(0.3)
        app.perform("new_split:right"); pump(0.2); ready(1, "otro panel"); scene(); shot("25-tarjetas-panel")
        app.perform("goto_split:left"); pump(0.3)
        windowShot("26-tarjetas-division")
        app.perform("goto_split:right"); app.perform("close_surface"); pump(0.3)

        // Los botones en ventanas de varios anchos y en un panel dividido.
        for (i, n) in [100, 80, 60].enumerated() {
            app.reload(settings("window-width = \(n)")); app.perform("new_window"); pump(0.2); ready(1, "ventana de \(n) columnas")
            run("cd ~/proyectos/tienda-online"); ready(2, "carpeta larga"); run("clear"); ready(1, "limpio"); run("ls /nada"); ready(2, "fallo a \(n) columnas")
            check("botones a \(n) columnas", view.cols == n && buttonCount(done()[0].card) == 3)
            mouse(.mouseMoved, col: 1, y: done()[0].header! + 4); shot("\(28 + i)-tarjetas-botones-\(n)")
            if n > 60 {
                app.perform("new_split:right"); pump(0.2); ready(1, "panel estrecho"); run("ls /nada"); ready(2, "fallo en el panel estrecho")
                check("botones en un panel dividido", view.cols < 50 && buttonCount(done()[0].card) == (view.cols > 40 ? 3 : 2))
                mouse(.mouseMoved, col: 1, y: done()[0].header! + 4); windowShot("\(31 + i)-tarjetas-botones-division-\(n)")
            }
            ctl.window?.close(); pump(0.2)
        }
        // Un shell que falla nada más empezar se queda a la vista, sin nada en marcha.
        app.reload(settings()); app.perform("new_window"); let dead = view
        wait("shell a punto de morir") { layout().frames.last?.state == .writing }
        run("exit 3"); wait("el shell termina") { dead.hasExited }; pump(0.2)
        check("sin temporizador tras morir el shell", view === dead && !dead.isTicking && layout().frames.allSatisfy { $0.state != .running })
        ctl.window?.close(); pump(0.2)

        // Vista clásica al momento, y vuelta.
        app.reload(settings("command-cards = false")); check("vista clásica al recargar con command-cards = false", layout().frames.isEmpty && layout().rows.allSatisfy { $0.from == 0 })
        shot("27-tarjetas-desactivadas")
        app.reload(settings("command-cards = false\nkeybind = cmd+j=next_command\nkeybind = f7=next_command")); run("clear; cat -v"); pump(0.4)
        key("\u{F700}", 126, [.command, .function]); key("j", 38, .command); key("\u{F70A}", 98, .function); key("\r", 36)
        wait("sin tarjetas, sus atajos llegan al programa") { shows("^[[A^[[18~\n^[[A^[[18~\n") && v.selectedCard == nil }
        key("\u{4}", 2, .control); pump(0.3)
        app.reload(settings()); check("al activarlas vuelven", !layout().frames.isEmpty)
        app.reload(settings("command-cards = false")); app.perform("new_window"); pump(0.6); run("echo clasica"); wait("panel nuevo sin tarjetas") { shows("\nclasica") && layout().frames.isEmpty }
        app.reload(settings()); check("sin integrar no hay ni rastro", layout().frames.isEmpty)
        ctl.window?.close(); pump(0.2); ctl.window?.close(); pump(0.2)
    }
    private func layout(_ t: Terminal) -> Layout { t.layout() }
    private func buttonCount(_ id: UInt32) -> Int { view.session.withTerminal { $0.cardHeader(id, buttons: true)?.buttons.count ?? 0 } }
    private func done0(_ t: Terminal, last: Bool = false) -> UInt32 { let d = t.layout().frames.filter { $0.state == .done }; return (last ? d.last : d.first)?.card ?? 0 }
    /// Todos los paneles de la ventana, con sus separadores.
    private func windowShot(_ name: String) {
        pump(0.1)
        let c = ctl.container, s = ctl.window!.backingScaleFactor, size = c.bounds.size
        guard let g = CGContext(data: nil, width: Int(size.width * s), height: Int(size.height * s), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
        g.setFillColor(c.dividerColor.cgColor); g.fill(CGRect(x: 0, y: 0, width: size.width * s, height: size.height * s))
        for v in ctl.panes { if let i = v.snapshot() { g.draw(i, in: CGRect(x: v.frame.minX * s, y: (size.height - v.frame.maxY) * s, width: CGFloat(i.width), height: CGFloat(i.height))) } }
        if let i = g.makeImage() { try? NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png")) }
    }

    private func panelShot(_ name: String) {
        pump(0.4)
        let v = ctl.root.side
        guard let r = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return }
        v.cacheDisplay(in: v.bounds, to: r)
        try? r.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png"))
    }

    /// Repositorio temporal con remoto en disco y un `gh` simulado: nada sale del equipo.
    private func gitSteps() {
        let fm = FileManager.default, base = NSTemporaryDirectory() + "ant-humo-\(getpid())", work = base + "/tienda"
        try? fm.createDirectory(atPath: work, withIntermediateDirectories: true)
        defer { try? fm.removeItem(atPath: base) }
        for (k, v) in ["GIT_CONFIG_GLOBAL": "/dev/null", "GIT_AUTHOR_NAME": "Ana", "GIT_AUTHOR_EMAIL": "a@example.com", "GIT_COMMITTER_NAME": "Ana", "GIT_COMMITTER_EMAIL": "a@example.com"] { setenv(k, v, 1) }
        let script = """
        git init -q -b main && git init -q --bare ../remoto.git && git remote add origin ../remoto.git
        c() { echo "$1" >> "$2"; git add -A; git commit -qm "$1"; }
        c 'Estructura inicial' LEEME.md; c 'Catálogo de productos' catalogo.swift; git tag v1.0; git push -q -u origin main
        git switch -qc arreglo main; c 'Corrige redondeo de precios' precios.swift; c 'Prueba del redondeo' pruebas.swift
        git switch -q main; c 'Actualiza dependencias' deps.txt; git merge -q --no-ff -m 'Fusiona arreglo inicial' arreglo~1
        git switch -qc feature/carrito main~1; c 'Añade carrito' carrito.swift; c 'Total con impuestos' carrito.swift
        echo cambio >> carrito.swift; echo nuevo > cupones.swift; echo '- guía' >> LEEME.md
        """
        let r = Command.run("/bin/sh", ["-c", script], in: work); check("repositorio de prueba \(r.err)", r.ok)
        let g = ctl.git
        func git(_ a: String...) -> String { Command.run(Command.find("git")!, a, in: work).line }
        func idle() -> Bool { g.busy == nil }
        var f = view.window!.frame; f.size.width = 1200; f.size.height = 760; view.window!.setFrame(f, display: true)
        check("sin repo no hay panel", !ctl.root.isSideVisible)
        let cols = view.cols
        run("cd '\(work)'"); wait("el panel aparece al entrar en el repo") { ctl.root.isSideVisible && g.snap.branch == "feature/carrito" }
        check("el terminal cede sitio y el PTY se entera", view.cols < cols)
        check("detecta el origen de la rama", g.snap.base?.name == "main" && g.snap.base?.ahead == 2 && g.snap.base?.behind == 2)
        check("el foco sigue en el terminal", view.window?.firstResponder === view)
        panelShot("5-git-origen")
        g.scope = .all; wait("grafo de todas las ramas") { g.snap.commits.contains { $0.subject == "Prueba del redondeo" } && g.rows.contains { $0.width > 1 } }

        // Cherry-pick de dos commits elegidos en el grafo
        g.selection = Set(g.snap.commits.filter { ["Corrige redondeo de precios", "Prueba del redondeo"].contains($0.subject) }.map(\.id))
        panelShot("6-git-seleccion")
        g.cherryPick(g.selected); wait("cherry-pick múltiple en orden") { idle() && git("log", "-2", "--format=%s") == "Prueba del redondeo\nCorrige redondeo de precios" }

        // Commit escribiendo en el panel
        g.tab = .changes; wait("detecta los cambios") { g.snap.changes.count == 3 }
        g.stage(g.snap.changes.filter { $0.path != "LEEME.md" }); wait("prepara archivos") { idle() && g.snap.staged.count == 2 }
        func editor(_ v: NSView) -> NSTextView? { v as? NSTextView ?? v.subviews.lazy.compactMap(editor).first }
        if let t = editor(ctl.root.side) {
            view.window!.makeFirstResponder(t); t.insertText("Añade cupones", replacementRange: t.selectedRange()); pump(0.1)
            panelShot("7-git-cambios")
            key("\r", 36, .command)
        } else { check("campo de mensaje", false) }
        wait("⌘↩ confirma lo preparado") { idle() && git("log", "-1", "--format=%s") == "Añade cupones" && g.snap.changes.map(\.path) == ["LEEME.md"] && g.message.isEmpty }
        ctl.focus(view)

        // Un cambio hecho desde el terminal llega solo al panel
        run("git commit -qam 'Desde el terminal'"); wait("refleja commits hechos en el terminal") { g.snap.commits.contains { $0.subject == "Desde el terminal" } && g.snap.changes.isEmpty }

        // Conflicto
        _ = Command.run("/bin/sh", ["-c", "git switch -qc choque main~1 && echo otro > carrito.swift && git add -A && git commit -qm 'Choca' && git switch -q feature/carrito"], in: work)
        g.scope = .compare("choque"); wait("comparar con otra rama") { g.snap.branch == "feature/carrito" && g.snap.commits.contains { $0.subject == "Choca" } }
        g.cherryPick(g.snap.commits.filter { $0.subject == "Choca" }); wait("conflicto visible") { idle() && g.snap.operation == .cherryPick && g.snap.conflicts == 1 && g.notice?.isError == true }
        panelShot("8-git-conflicto")
        GitPanelModel.autoAnswer = "x"
        g.resolve(.abort); check("y dice qué hace: \(g.busy ?? "nada")", g.busy == "cherry-pick --abort…"); wait("abortar lo deja limpio") { idle() && g.snap.operation == nil && g.snap.changes.isEmpty }

        // Push a un remoto en disco y PR con `gh` simulado
        g.push(); wait("publicar rama") { idle() && g.snap.isPublished && !git("ls-remote", "origin", "refs/heads/feature/carrito").isEmpty }
        let fake = base + "/gh", state = base + "/pr"
        try? """
        #!/bin/sh
        if [ "$2" = create ]; then cat > '\(state)'; echo https://github.com/ana/tienda/pull/12; exit 0; fi
        if [ -f '\(state)' ]; then echo '{"number":12,"title":"Carrito","state":"OPEN","url":"https://github.com/ana/tienda/pull/12","isDraft":false,"baseRefName":"main","reviewDecision":"REVIEW_REQUIRED","statusCheckRollup":[{"conclusion":"SUCCESS"},{"conclusion":"SUCCESS"},{"status":"IN_PROGRESS","conclusion":""}]}'
        else echo 'no pull requests found for branch' >&2; exit 1; fi
        """.write(toFile: fake, atomically: true, encoding: .utf8); chmod(fake, 0o755)
        let realGH = GitHubCLI.path; GitHubCLI.path = fake
        // La URL parece de GitHub, pero el push va al disco.
        _ = git("remote", "set-url", "origin", "https://github.com/ana/tienda.git"); _ = git("remote", "set-url", "--push", "origin", base + "/remoto.git")
        g.tab = .pr; g.refresh(); wait("rama sin PR") { g.pr == .none }
        panelShot("9-git-pr-nueva")
        g.prTitle = "Carrito"; g.createPR(); wait("crear PR") { if case .found(let p) = g.pr { return idle() && p.number == 12 && p.passed == 2 }; return false }
        panelShot("10-git-pr")
        GitHubCLI.path = realGH; GitPanelModel.autoAnswer = nil

        app.perform("toggle_git_panel"); check("⌘⌥G oculta el panel", !ctl.root.isSideVisible && view.cols == cols)
        app.perform("toggle_git_panel"); check("⌘⌥G lo muestra", ctl.root.isSideVisible)
        app.perform("toggle_git_panel"); run("cd /usr/share"); pump(0.6)
    }

    private func paletteSteps() {
        let original = ctl
        func open() -> PalettePanel? {
            key("P", 35, [.command, .shift])
            pump(0.4)
            return win.window?.attachedSheet as? PalettePanel
        }
        func press(_ p: PalettePanel, _ chars: String, _ code: UInt16) {
            p.sendEvent(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                         windowNumber: p.windowNumber, context: nil, characters: chars, charactersIgnoringModifiers: chars,
                                         isARepeat: false, keyCode: code)!)
        }
        guard let panel = open() else { check("⌘⇧P abre la paleta", false); return }
        check("la paleta muestra el atajo configurado", panel.model.shortcuts["new_tab"] == "⌘T")
        if let v = panel.contentView, let b = v.bitmapImageRepForCachingDisplay(in: v.bounds) {
            v.cacheDisplay(in: v.bounds, to: b)
            try? b.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/paleta.png"))
        }
        press(panel, "\u{F701}", 125)
        check("la flecha baja por la paleta", panel.model.selected == "new_window")
        (panel.firstResponder as? NSTextView)?.insertText("zzz999", replacementRange: NSRange(location: NSNotFound, length: 0))
        pump(0.1)
        check("sin coincidencias no hay acción", panel.model.selected == nil)
        if panel.model.selected == nil { press(panel, "\r", 36) }
        press(panel, "\u{1b}", 53)
        wait("Escape devuelve el foco al terminal") { win.window?.attachedSheet == nil && win.window?.firstResponder === view }
        guard let second = open() else { check("reabrir la paleta", false); return }
        (second.firstResponder as? NSTextView)?.insertText("nueva pestana", replacementRange: NSRange(location: NSNotFound, length: 0))
        pump(0.1)
        check("la paleta admite búsquedas sin tilde", second.model.query == "nueva pestana" && second.model.selected == "new_tab")
        press(second, "\r", 36)
        wait("Intro abre una pestaña desde la paleta") { ctl !== original && shows("ant%") }
        if ctl !== original { win.remove(ctl) }
    }

    private func steps() {
        app.reload(Config.parse("command = env PS1='ant%% ' /bin/zsh -f -i\nworking-directory = /usr/share\nwindow-width = 90\nwindow-height = 28\ncursor-style-blink = false\nconfirm-close-surface = false"))
        app.perform("new_window")
        NSApp.activate()
        wait("el shell muestra el prompt") { shows("ant%") }
        run("tty; stty size; echo $((6*7))-ñ-日本")
        wait("entrada, salida y UTF-8") { shows("42-ñ-日本") && shows("/dev/ttys") }
        check("tamaño inicial del PTY", shows("28 90"))

        paletteSteps()

        // Teclas reales a través de NSEvent
        type("echo abX"); key("\u{7f}", 51); type("c"); key("\r", 36)
        wait("retroceso e intro") { shows("\nabc") }
        run("sleep 50"); pump(0.3); key("\u{3}", 8, .control)
        run("echo st=$?"); wait("Ctrl+C interrumpe") { shows("st=130") }
        view.setMarkedText("´", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        check("tecla muerta en composición", view.hasMarkedText())
        type("á"); wait("tecla muerta resuelta") { !view.hasMarkedText() && shows("ant% á") }
        key("\u{15}", 32, .control)

        run("clear; for i in {0..15}; do print -nP \"%K{$i}  %k\"; done; echo; for i in {0..71}; do printf '\\e[48;2;%d;%d;%dm ' $((255-i*3)) $((i*3)) 160; done; printf '\\e[0m\\n'")
        run("printf '\\e[1mnegrita\\e[0m \\e[3mcursiva\\e[0m \\e[4msubrayado\\e[0m \\e[4:3;58:2::255:80:80mondulado\\e[0m \\e[9mtachado\\e[0m \\e[7minverso\\e[0m \\e[2mtenue\\e[0m\\n'")
        run("print '┌──┬──┐ ╔══╦══╗ ╭──╮ ┏━┳━┓ █▓▒░ ▁▂▃▄▅▆▇█ ⣿⡇⠿\\n│  │  │ ║  ║  ║ │  │ ┃ ┃ ┃ ▌▐▀▄ \\n├──┼──┤ ╠══╬══╣ ╰──╯ ┣━╋━┫\\n└──┴──┘ ╚══╩══╝ ╒╤╕╓╥╖ ┗━┻━┛'; echo '日本語 한국어 😀 👨‍👩‍👧 🇪🇸 👍🏽 é ñ → λ'")
        wait("colores y Unicode") { shows("👨‍👩‍👧") && shows("╬") }
        shot("1-colores")

        // Selección con ratón y portapapeles
        run("clear; echo copiar esto"); wait("texto para copiar") { view.session.withTerminal { $0.rowText(0) == "copiar esto" } }
        mouse(.leftMouseDown, 0, 0); mouse(.leftMouseDragged, 5, 0); mouse(.leftMouseUp, 5, 0)
        key("c", 8, .command)
        check("copiar con arrastre y ⌘C", TerminalView.pasteboard.string(forType: .string) == "copiar")
        mouse(.leftMouseDown, 8, 0, clicks: 2); mouse(.leftMouseUp, 8, 0, clicks: 2); key("c", 8, .command)
        check("doble clic selecciona palabra", TerminalView.pasteboard.string(forType: .string) == "esto")
        TerminalView.pasteboard.clearContents(); TerminalView.pasteboard.setString("echo uno\necho dos", forType: .string)
        key("v", 9, .command); wait("⌘V pega sin ejecutar") { shows("echo dos") && !shows("\nuno") }
        key("\r", 36); wait("lo pegado se ejecuta con intro") { shows("\nuno\ndos") }

        // Historial y búsqueda
        run("clear; seq 1 3000"); wait("salida larga") { shows("\n3000") }
        app.perform("scroll_page_up"); check("desplazar historial", view.session.withTerminal { $0.viewOffset > 0 })
        shot("2-historial")
        app.perform("start_search"); pump(0.1)
        (view.window?.firstResponder as? NSTextView)?.insertText("1234", replacementRange: NSRange(location: NSNotFound, length: 0)); pump(0.2)
        check("búsqueda encuentra 1234", view.session.withTerminal { t in (0..<t.rows).contains { Terminal.visible(t, $0).contains("1234") } })
        let originalMatch = view.searchUI.current
        view.session.write(Array("echo 12''34\r".utf8))
        wait("el contador se actualiza con la salida") { view.searchUI.label?.stringValue == "2/2" }
        app.perform("navigate_search:next")
        check("avanza al resultado nuevo", view.searchUI.current != originalMatch && view.searchUI.label?.stringValue == "1/2")
        app.perform("navigate_search:previous")
        check("vuelve al resultado anterior", view.searchUI.current == originalMatch)
        view.endSearch(); app.perform("scroll_to_bottom")

        partialSteps()
        followSteps()

        // Programa a pantalla completa con ratón y redimensionado
        run("vim -u NONE -i NONE -n -c 'set mouse=a ttymouse=sgr number' -c 'syntax on' /etc/zshrc")
        pump(0.1); wait("vim en pantalla alternativa") { view.session.withTerminal { $0.isAlt && $0.modes.mouse != .off } && shows("  1 ") }
        mouse(.leftMouseDown, 10, 4); mouse(.leftMouseUp, 10, 4)
        run(":echo 'L' . line('.')"); wait("clic de ratón en vim") { shows("L5") }
        var f = view.window!.frame; f.size.width += 160; f.size.height += 90; view.window!.setFrame(f, display: true); pump(0.2)
        let (c, r) = (view.cols, view.rows)
        run(":echo &columns 'x' &lines"); wait("vim ve el nuevo tamaño (\(c)x\(r))") { shows("\(c) x \(r)") && c > 90 }
        shot("3-vim")
        run(":q!"); wait("al salir vuelve el historial") { view.session.withTerminal { !$0.isAlt } && shows("ant%") }

        // Divisiones
        run("cd /usr/lib"); pump(0.3)
        key("d", 2, .command); wait("⌘D divide") { ctl.panes.count == 2 && shows("ant%") }
        run("pwd; stty size"); wait("el panel hereda el directorio") { shows("\n/usr/lib") }
        check("el PTY conoce el tamaño del panel", shows("\(view.rows) \(view.cols)") && view.cols < c)
        let right = view
        app.perform("new_split:down"); wait("división vertical") { ctl.panes.count == 3 && shows("ant%") }
        app.perform("goto_split:left"); check("navegar entre paneles", ctl.active !== right && ctl.active === ctl.panes[0])
        app.perform("toggle_split_zoom"); pump(0.1); check("ampliar panel", view.cols == c); app.perform("toggle_split_zoom"); pump(0.1)
        run("exit"); wait("exit cierra solo su panel") { ctl.panes.count == 2 }

        // Pestañas
        let first = ctl
        key("t", 17, .command); wait("⌘T abre pestaña") { win.tabs.count == 2 && ctl !== first && shows("ant%") }
        app.perform("previous_tab"); pump(0.1); check("cambiar de pestaña", ctl === first && view.window?.firstResponder === view && win.tabs[1].root.isHidden)
        let pid = win.tabs[1].active!.session.pid
        win.remove(win.tabs[1]); wait("cerrar pestaña termina su shell") { win.tabs.count == 1 && kill(pid, 0) != 0 }
        tabSteps()
        groupSteps()
        groupEdgeSteps()
        iconSteps()

        gitSteps()
        let classic = app.config
        cardSteps()
        placeSteps()
        app.reload(classic); pump(0.1)

        // Tamaño de letra y rendimiento
        let before = view.cols; key("+", 24, .command); app.perform("increase_font_size:3"); pump(0.1)
        check("aumentar letra reduce columnas", view.cols < before); app.perform("reset_font_size")
        let t0 = Date(); run("clear; seq 1 400000; echo FIN"); wait("avalancha de 400 000 líneas", 15) { shows("\nFIN") }
        print(String(format: "  avalancha: %.2f s", Date().timeIntervalSince(t0)))
        // Tamaño y contenido fijos, para comparar entre versiones. El límite es para texto corriente.
        let plain = frameTime((1...100).map { "\($0)" }.joined(separator: "\r\n"))
        check(String(format: "construir fotograma: %.3f ms (límite 0,05)", plain), plain < 0.05)
        // Tarjetas de una línea de salida: el caso con más marcos y cabeceras.
        let mark = { (s: String) in "\u{1b}]133;\(s)\u{7}" }
        let cards = (1...20).map { mark("A;k=x") + "$ " + mark("B;k=x") + "seq \($0)\r\n" + mark("C;k=x;cmd=seq") + "\($0)\r\n" + mark("D;k=x;e=\($0 % 2)") }.joined() + mark("A;k=x") + "$ " + mark("B;k=x")
        let framed = frameTime(cards, cards: true)
        check(String(format: "construir fotograma con tarjetas: %.3f ms (límite 0,05)", framed), framed < 0.05)
        print(String(format: "  lo mismo sin mostrarlas: %.3f ms", frameTime(cards)))
        // Una pantalla grande con texto largo. Solo informa: queda demasiado cerca del límite para fallar por ello. Diez tarjetas con cuatro líneas de `ls -l`.
        let long = (1...20).map { i in
            let files = (1...4).map { "-rw-r--r--  1 usuario  staff  \(1000 + i * 37 + $0) Dec 24 15:0\($0) archivo-\(i)-\($0).txt\r\n" }.joined()
            return mark("A;k=x") + "$ " + mark("B;k=x") + "ls -l\r\n" + mark("C;k=x;cmd=ls\\ -l") + files + mark("D;k=x;e=0")
        }.joined() + mark("A;k=x") + "$ " + mark("B;k=x")
        print(String(format: "  60 filas con texto largo y tarjetas: %.3f ms", frameTime(long, rows: 60, cards: true)))
        print(String(format: "  con todas las celdas llenas: %.3f ms", frameTime(String(repeating: "abcdefghij", count: 300))))

        historySteps()
        noticeSteps()
        taskSteps()

        // Salir: los shells terminan después de guardar, y eso no olvida las fijadas.
        win.rename(ctl, "queda"); win.setPinned(ctl, true); let last = ctl.active!.session.pid
        check("salir no olvida las fijadas", app.applicationShouldTerminate(NSApp) == .terminateNow); pump(0.5)
        check("ni al terminar sus shells", kill(last, 0) != 0 && Tabs.load().map(\.name) == ["queda"])
    }
    // MARK: Histórico

    private var historyDir: String { home + "/.local/state/antterm/history" }
    /// Todo lo que hay escrito en el histórico.
    private func onDisk() -> String {
        let e = FileManager.default.enumerator(atPath: historyDir)
        return (e?.allObjects as? [String] ?? []).compactMap { try? String(contentsOfFile: historyDir + "/" + $0, encoding: .utf8) }.joined().replacingOccurrences(of: "\r\n", with: "\n")
    }
    private func text(_ v: TerminalView) -> String { v.session.withTerminal { $0.screenText } }
    private func newTab() { app.perform("new_tab"); wait("pestaña nueva") { shows("ant%") } }

    private func historySteps() {
        let fm = FileManager.default, r = app.recorder, base = app.config
        app.perform("reset"); run("cd ~; clear"); pump(0.3)
        check("sin empezar no hay nada en disco", !fm.fileExists(atPath: historyDir))
        app.startHistory(); let store = r.store!, main = ctl

        // Cerrar y reabrir
        newTab(); win.remove(ctl); check("una pestaña sin usar no se guarda", store.closed().isEmpty && !onDisk().contains("title"))
        newTab(); run("cd /usr/lib; print '\\e[31mcolorada\\e[0m'"); wait("texto en color") { shows("\ncolorada") }; pump(0.6)
        win.rename(ctl, "api"); win.setColor(ctl, TabColor("red")); win.remove(ctl)
        check("al cerrarla entra en el histórico", store.closed().map(\.name) == ["api"] && store.closed()[0].panes[0].directory == "/usr/lib")
        key("T", 17, [.command, .shift]); wait("⌘⇧T la trae") { ctl.name == "api" && text(view).components(separatedBy: "ant%").count == 4 }
        check("con su contenido, color y carpeta", shows("\ncolorada\n") && ctl.color?.id == "red" && view.session.workingDirectory == "/usr/lib")
        check("el color del texto también", view.session.withTerminal { t in (0..<t.rows).contains { t.rowText($0) == "colorada" && t.line(abs: t.viewTopAbs + $0)!.cells[0].fg == 0x0100_0001 } })
        check("y ya no está en el histórico", store.closed().isEmpty); shot("historico-reabierta")
        run("echo sigo $((6*7))"); wait("el shell responde") { shows("sigo 42") }
        win.remove(ctl); app.perform("reopen_tab"); pump(0.5)
        check("cerrar y reabrir otra vez no duplica", store.closed().isEmpty && text(view).components(separatedBy: "Sesión anterior").count == 3 && shows("sigo 42"))
        win.remove(ctl); app.perform("reopen_tab"); pump(0.5); win.remove(ctl); app.perform("reopen_tab"); pump(0.5)
        check("sin usarla no acumula notas", text(view).components(separatedBy: "Sesión anterior").count == 3)
        win.remove(ctl); r.clear(); check("vaciar", store.closed().isEmpty && !onDisk().contains("colorada"))

        // Divisiones, y un panel cerrado aparte
        newTab(); run("echo UNO"); app.perform("new_split:right"); wait("dos") { shows("ant%") }; run("echo DOS"); app.perform("new_split:down"); wait("tres") { shows("ant%") }; run("echo TRES"); pump(0.4)
        ctl.container.tree = ctl.container.tree?.settingRatio({ if case .split(let k, _, _, _, _) = ctl.container.tree! { return k }; return UUID() }(), 0.3)
        let shape = ctl.layout
        do {
            let original = win, before = app.windows.count
            let path = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString).path
            defer { try? fm.removeItem(atPath: path) }
            let active = ctl.panes.firstIndex { $0 === view }
            try app.saveWorkspace(to: path)
            try app.openWorkspace(at: path)
            wait("shell limpio en el espacio") { self.win !== original && self.shows("ant%") }
            check("espacio con divisiones y foco", ctl.layout == shape && ctl.panes.firstIndex { $0 === view } == active)
            check("sin salida anterior", !shows("TRES"))
            for copy in app.windows.dropFirst(before).reversed() { copy.window?.close() }
            original.window?.makeKeyAndOrderFront(nil); pump(0.2)
        } catch { check("espacio de trabajo: \(error)", false) }
        win.remove(ctl); app.perform("reopen_tab"); pump(0.6)
        check("vuelven las divisiones", ctl.panes.count == 3 && ctl.layout == shape)
        check("cada panel con lo suyo", zip(ctl.panes, ["UNO", "DOS", "TRES"]).allSatisfy { text($0.0).contains("\n" + $0.1 + "\n") })
        ctl.focus(ctl.panes[1]); app.perform("close_surface"); pump(0.2)
        check("un panel cerrado queda como pestaña propia", ctl.panes.count == 2 && store.closed().count == 1 && store.text(store.closed()[0].id, 0)?.contains("DOS") == true)
        win.remove(ctl); r.clear()

        // Una ventana entera
        app.perform("new_window"); pump(0.5); for n in ["v1", "v2", "v3"] { if n != "v1" { newTab() }; win.rename(ctl, n); run("echo \(n)") }
        pump(0.5); let count = app.windows.count; win.window?.close(); pump(0.2)
        check("cerrar la ventana guarda sus tres", app.windows.count == count - 1 && store.lastGroup().map(\.name) == ["v1", "v2", "v3"])
        app.perform("reopen_tab"); pump(0.5)
        check("y un solo ⌘⇧T las trae en orden", names(win).suffix(3) == ["v1", "v2", "v3"] && ctl.name == "v3" && store.closed().isEmpty)

        // Guardado automático y ⌘K
        r.wait = { _ in 0.3 }; ctl.saveTimer?.invalidate(); ctl.saveTimer = nil
        run("echo se-guarda-solo"); wait("se guarda sin cerrar nada") { onDisk().contains("\nse-guarda-solo") }
        r.wait = { _ in 60 }; key("k", 40, .command); pump(0.3); r.clear()
        check("⌘K también lo borra del disco", !onDisk().contains("se-guarda-solo") && ctl.historyID != nil)

        // Sin parar de escribir
        r.wait = HistoryStore.wait(bytes:); ctl.saveTimer?.invalidate(); ctl.saveTimer = nil
        run("yes contenido"); pump(0.5); r.wait = { $0 == 0 ? 1 : HistoryStore.wait(bytes: $0) }; ctl.saveTimer?.invalidate(); ctl.saveTimer = nil; ctl.savedAt = .distantPast
        var saves = 0, seen = ctl.savedAt; var worst = 0.0, last = CACurrentMediaTime(); let end = last + 3
        while CACurrentMediaTime() < end { RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.005)); let n = CACurrentMediaTime(); worst = max(worst, n - last); last = n; if ctl.savedAt != seen { seen = ctl.savedAt; saves += 1 } }
        check(String(format: "con `yes` la app no se para: %.0f ms (límite 50)", worst * 1000), worst < 0.05)
        check("y se guarda una sola vez en 3 s", saves == 1)
        key("c", 8, .control); pump(0.3)
        for n in ["v3", "v2", "v1"] { win.remove(win.tabs.first { $0.name == n }!) }; r.clear()

        // Un guardado que falla: el temporal no se puede crear una vez
        func block(_ id: String) { try! fm.createSymbolicLink(atPath: historyDir + "/\(id)/.0.ansi.\(getpid())", withDestinationPath: "/no/existe/x") }
        newTab(); r.wait = { _ in 0.3 }; run("echo antes-visto"); wait("guardada") { onDisk().contains("\nantes-visto") }; pump(0.6)
        let failing = ctl.historyID!; block(failing)
        run("echo despues-visto"); wait("un guardado que falla se repite solo") { onDisk().contains("\ndespues-visto") }; pump(0.6)
        block(failing); app.perform("clear_screen"); r.clear()
        check("y si falla con ⌘K, lo borrado no se queda", !onDisk().contains("despues-visto"))
        wait("ni se pierde la pestaña") { store.get(failing) != nil }
        r.wait = HistoryStore.wait(bytes:); win.remove(ctl); r.clear()

        // Fijadas
        newTab(); win.rename(ctl, "fija"); win.setPinned(ctl, true); run("echo de-la-fija"); pump(0.5); let id = ctl
        app.perform("new_split:right"); wait("división") { shows("ant%") }
        while let w = app.windows.last?.window { w.close() }; pump(0.2)
        check("la fijada recuerda su entrada", Tabs.load().first?.history == id.historyID && id.historyID != nil)
        app.perform("new_window"); pump(0.6)
        check("vuelve con contenido y divisiones", win.tabs[0].name == "fija" && win.tabs[0].panes.count == 2 && text(win.tabs[0].panes[0]).contains("\nde-la-fija\n") && win.tabs[0].pinned)
        win.window?.close(); pump(0.2); app.perform("reopen_tab"); pump(0.6)
        check("y reabrirla no la duplica", app.tabs.filter { $0.name == "fija" }.count == 1 && Tabs.load().count == 1 && app.parked.isEmpty)
        while win.tabs.count > 1 { win.remove(win.tabs[0]) }; newTab(); win.remove(win.tabs[0]); r.clear()
        _ = main

        // Aviso de la última vez
        let previous = try! HistoryStore(directory: historyDir)
        for (i, n) in ["ayer 1", "ayer 2"].enumerated() {
            _ = previous.save(HistoryEntry(id: previous.newID(), title: "zsh", name: n, color: nil, pinned: false, layout: .one(0), panes: [SavedPane(directory: "/usr/share", command: "ls")],
                                           updated: HistoryDate.now, closed: HistoryDate.now, group: "9", order: i, byApp: true), ["de \(n)\r\n"])
        }
        app.startHistory(); app.offerSession(); pump(0.2)
        check("el aviso cuenta las pestañas", win.content.notice?.button.title == "Reabrir las 2 pestañas de la última vez" && win.content.notice!.frame.minY >= win.content.pages.frame.maxY); barShot("historico-aviso")
        win.content.notice?.closeButton.performClick(nil); check("× lo quita", win.content.notice == nil && view.frame.height > 100)
        app.offerSession(); run("echo hola"); wait("y ejecutar algo también") { win.content.notice == nil }
        app.offerSession(); win.content.notice?.button.performClick(nil); pump(0.6)
        check("el botón las abre", names(win).suffix(2) == ["ayer 1", "ayer 2"] && win.content.notice == nil && shows("de ayer 2") && view.session.workingDirectory == "/usr/share")
        app.offerSession(); check("y ya no queda nada que ofrecer", win.content.notice == nil)

        // Su grupo
        newTab(); win.rename(ctl, "con grupo"); win.setGroup(ctl, "api"); run("echo agrupada"); wait("se ejecuta") { shows("\nagrupada") }
        win.remove(ctl); check("cerrada, su grupo se va", win.groups.isEmpty); app.perform("reopen_tab"); pump(0.5)
        check("reabrirla la devuelve a su grupo", ctl.name == "con grupo" && ctl.group == "api" && win.groups.map(\.key) == ["api"])
        win.remove(ctl); r.clear(); check("con todo limpio", win.groups.isEmpty)

        historyWindowSteps(store)

        // Sin histórico
        let kept = ctl.historyID!; app.reload(Config.parse("tab-history = false"))
        check("al desactivarlo se borra lo de las abiertas", store.get(kept) == nil && ctl.historyID == nil)
        run("echo sin-rastro"); pump(0.6); win.remove(ctl); win.remove(ctl); check("y no se guarda nada", !onDisk().contains("sin-rastro") && store.closed().isEmpty)
        app.reload(base)
        withExtendedLifetime(previous) {}
    }

    private func historyWindowSteps(_ store: HistoryStore) {
        app.recorder.clear(); let open = win.tabs.count, now = HistoryDate.now
        func put(_ name: String?, _ dir: String, _ command: String?, _ days: Int, _ text: String, color: String? = nil, panes: Int = 1) {
            let t = now - days * 86_400
            let layout: SavedPanes = panes == 1 ? .one(0) : .split(axis: .horizontal, ratio: 0.5, a: .one(0), b: .one(1))
            let e = HistoryEntry(id: store.newID(), title: "zsh — \(dir)", name: name, color: color.flatMap { TabColor($0) }, pinned: false, layout: layout,
                                 panes: (0..<panes).map { SavedPane(directory: $0 == 0 ? dir : "/usr/bin", command: command) }, updated: t, closed: t, group: "\(days)\(name ?? "")".utf8.map { String($0, radix: 16) }.joined(), order: 0, byApp: false)
            check("preparar entrada", store.save(e, (0..<panes).map { $0 == 0 ? text : "segundo panel\r\n" }) == nil)
        }
        put("servidor", "/usr/lib", "npm test", 0, "% npm test\r\n\u{1b}[32m✓ 42 pruebas\u{1b}[0m en verde\r\n\u{1b}[1;31mun aviso\u{1b}[0m\r\n", color: "red", panes: 2)
        put(nil, "/usr/share", "git push", 1, "% git push\r\nTodo AL DÍA en origin\r\n")
        put("viejo", "/usr/bin", nil, 5, "nada\r\n")
        key("y", 16, .command); pump(0.4)
        guard let h = app.history, let m = Optional(h.model) else { check("⌘Y abre el histórico", false); return }
        check("⌘Y abre el histórico", h.window?.isVisible == true)
        wait("agrupado por días") { m.days.map(\.label).prefix(2) == ["Hoy", "Ayer"] && m.days.count == 3 }
        check("la primera, elegida y con su contenido", m.selected == m.days[0].rows[0].id && m.days[0].rows[0].title == "servidor")
        wait("vista previa de todos sus paneles") { m.preview.map(\.directory) == ["/usr/lib", "/usr/bin"] && String(m.preview[0].text.characters).contains("42 pruebas") }
        func shotOf(_ name: String) {
            pump(0.4); let v = h.window!.contentView!
            if let b = v.bitmapImageRepForCachingDisplay(in: v.bounds) { v.cacheDisplay(in: v.bounds, to: b); try? b.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png")) }
        }
        h.window!.appearance = NSAppearance(named: .darkAqua); shotOf("historico-oscuro"); h.window!.appearance = NSAppearance(named: .aqua); shotOf("historico-claro"); h.window!.appearance = nil
        func rows() -> [String] { m.days.flatMap(\.rows).map(\.title) }
        m.query = "SERVI"; wait("busca por nombre") { !m.isSearching && rows() == ["servidor"] }
        m.query = "usr/share"; wait("por carpeta") { !m.isSearching && rows().count == 1 && rows() != ["servidor"] }
        m.query = "servidor"; m.query = "al día"; wait("por contenido, y lo anterior se descarta") { !m.isSearching && m.days.flatMap(\.rows).map(\.found) == ["Todo AL DÍA en origin"] }; shotOf("historico-buscar")
        m.query = "nada de esto"; wait("sin resultados") { !m.isSearching && m.days.isEmpty && m.preview.isEmpty }
        m.query = ""; wait("vaciar la búsqueda lo trae todo") { rows().count == 3 }
        let old = m.days[2].rows[0].id; m.selected = old; m.delete(); wait("borrar una") { rows().count == 2 }
        check("quita también su carpeta", !FileManager.default.fileExists(atPath: historyDir + "/" + old))
        // Teclado, con el foco en el buscador
        let panel = h.window!; app.testKeyWindow = panel
        func press(_ chars: String, _ code: UInt16, _ mods: NSEvent.ModifierFlags = []) {
            let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: mods, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: panel.windowNumber, context: nil,
                                     characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
            if !mods.contains(.command) || !NSApp.mainMenu!.performKeyEquivalent(with: e) { panel.sendEvent(e) }
        }
        func focusSearch() {
            func find(_ v: NSView) -> NSTextField? { (v as? NSTextField).flatMap { $0.isEditable ? $0 : nil } ?? v.subviews.lazy.compactMap(find).first }
            if let f = find(panel.contentView!) { panel.makeFirstResponder(f) }
        }
        press("\u{F701}", 125); check("la flecha baja", m.selected == m.days[1].rows[0].id); press("\u{F700}", 126)
        focusSearch(); (panel.firstResponder as? NSTextView)?.insertText("serv", replacementRange: NSRange(location: NSNotFound, length: 0)); pump(0.5)
        check("se escribe en el buscador", m.query == "serv" && rows() == ["servidor"])
        press("\u{7f}", 51, .command); pump(0.4); check("⌘⌫ escribiendo no borra la pestaña", store.closed().count == 2)
        m.query = ""; pump(0.4)
        let panes = ctl.panes.count, tabsBefore = win.tabs.count; run("echo sigue-aqui"); wait("texto") { shows("\nsigue-aqui") }
        press("k", 40, .command); pump(0.2); check("⌘K no limpia el terminal de detrás", shows("sigue-aqui"))
        press("w", 13, .command); pump(0.2)
        check("⌘W cierra el histórico y no el terminal", !panel.isVisible && ctl.panes.count == panes && win.tabs.count == tabsBefore)
        app.testKeyWindow = nil
        app.perform("show_history"); wait("otra vez las dos") { rows().count == 2 }
        // Otra copia de la app con una abierta
        let other = try! HistoryStore(directory: historyDir)
        var live = store.closed()[0]; live = HistoryEntry(id: other.newID(), title: "zsh", name: "viva", color: nil, pinned: false, layout: .one(0), panes: [live.panes[0]], updated: now, closed: nil, group: "", order: 0, byApp: false)
        _ = other.save(live, ["texto\r\n"]); m.recorder.delete(live.id)
        check("no se borra lo que tiene abierto otra copia", other.text(live.id, 0) != nil); _ = other.delete(live.id)
        withExtendedLifetime(other) {}
        m.selected = m.days[1].rows[0].id; m.query = "SERVI"; press("\r", 36); wait("Intro nada más escribir reabre lo buscado") { ctl.name == "servidor" }; m.query = ""
        check("Intro la reabre en la ventana", win.tabs.count == open + 1 && ctl.name == "servidor" && ctl.panes.count == 2)
        wait("y sale de la lista") { rows().count == 1 }
        h.askClear(); wait("vaciar pide confirmación") { h.window?.attachedSheet != nil }
        h.window!.endSheet(h.window!.attachedSheet!, returnCode: .alertSecondButtonReturn); pump(0.4); check("cancelar no borra", store.closed().count == 1)
        h.askClear(); pump(0.4); h.window!.endSheet(h.window!.attachedSheet!, returnCode: .alertFirstButtonReturn)
        wait("al confirmar queda vacío") { store.closed().isEmpty && m.days.isEmpty }; shotOf("historico-vacio")
        check("sin tocar las abiertas", store.get(ctl.historyID!) != nil)
        h.window?.close(); win.window?.makeKeyAndOrderFront(nil); win.remove(ctl); app.recorder.clear(); pump(0.2)
    }

    // MARK: Inglés

    /// Con ANTTERM_LANGUAGE=en: abre cada parte de la app y busca textos en español o claves sin traducir.
    /// SwiftUI no deja leer sus textos desde dentro: el panel Git, el histórico y las tareas se miran en las capturas.
    private func englishSteps() {
        // Las palabras del catálogo español que no salen en el inglés.
        func words(_ s: String) -> Set<String> { Set(s.split { !$0.isLetter }.filter { $0.count > 3 }.map { $0.lowercased() }) }
        func catalog(_ id: String) -> Set<String> {
            let s = (try? String(contentsOfFile: "rust/core/locales/\(id).txt", encoding: .utf8)) ?? ""
            return s.split(separator: "\n").filter { !$0.hasPrefix("#") }.reduce(into: []) { $0.formUnion(words($1.components(separatedBy: " = ").dropFirst().joined(separator: " "))) }
        }
        let spanish = catalog("es").subtracting(catalog("en"))
        check("catálogos a mano (hay que lanzarla desde la carpeta del proyecto)", spanish.count > 200)
        // `tienda` es la carpeta de la prueba.
        func bad(_ s: String) -> Bool { !words(s).isDisjoint(with: spanish.subtracting(["tienda"])) || s.contains { "áéíóúñ¿¡«»{}".contains($0) } || s.range(of: "^[a-z]+(\\.[a-z_]+)+$", options: .regularExpression) != nil }
        func clean(_ what: String, _ texts: [String]) {
            let wrong = texts.filter(bad)
            check("\(what): \(texts.count) textos en inglés\(wrong.isEmpty ? "" : ", menos \(wrong)")", !texts.isEmpty && wrong.isEmpty)
        }
        func titles(_ m: NSMenu) -> [String] { m.items.flatMap { [$0.title, $0.toolTip ?? ""] + ($0.submenu.map(titles) ?? []) }.filter { !$0.isEmpty } }
        func texts(_ v: NSView) -> [String] {
            [v.accessibilityLabel(), v.toolTip, (v as? NSButton)?.title, (v as? NSTextField)?.stringValue, (v as? NSTextField)?.placeholderString].compactMap { $0 }.filter { !$0.isEmpty } + v.subviews.flatMap(texts)
        }
        func picture(_ v: NSView, _ name: String) {
            pump(0.5)
            guard let b = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { check("captura \(name)", false); return }
            v.cacheDisplay(in: v.bounds, to: b); try? b.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png"))
        }
        for k in ["LC_ALL", "LC_CTYPE", "LANG"] { unsetenv(k) }
        let common = "working-directory = \(home)/tienda\ncursor-style-blink = false\nconfirm-close-surface = false\ncommand-cards = true\n"
        app.reload(Config.parse(common)); app.startHistory(); app.perform("new_window"); NSApp.activate()
        wait("el shell muestra el prompt") { shows("~/tienda") || shows("tienda %") }

        // Menús y lo que pone macOS
        let menu = NSApp.mainMenu!
        check("los menús principales", menu.items.map(\.title) == ["antTerm", "File", "Edit", "View", "Panes", "Window"]); clean("menús", titles(menu))
        check("las pestañas siguen debajo del panel Git", menu.items[3].submenu!.items.map(\.title).suffix(7).prefix(2) == ["Git panel", "Tabs"])
        check("los botones de macOS", Bundle(for: NSApplication.self).localizedString(forKey: "Cancel", value: nil, table: "Common") == "Cancel" && NSSavePanel().prompt == "Save")
        // Solo los nuestros: macOS añade los suyos más tarde.
        func own(_ m: NSMenu) -> [String] { m.items.flatMap { ($0.representedObject is String || $0.hasSubmenu ? [$0.title] : []) + ($0.submenu.map(own) ?? []) } }
        let before = own(menu); unsetenv("ANTTERM_LANGUAGE"); try? FileManager.default.createDirectory(atPath: home + "/ajustes", withIntermediateDirectories: true)
        try? "language = es\n".write(toFile: home + "/ajustes/config", atomically: true, encoding: .utf8); app.reload()
        check("recargar con otro idioma no mezcla los menús", own(NSApp.mainMenu!) == before); app.reload(Config.parse(common))
        clean("menú del terminal", titles(AppDelegate.contextMenu(app.config, card: [], file: [])))

        // La configuración nace en inglés
        try? FileManager.default.removeItem(atPath: home + "/ajustes/config"); app.perform("tab_position:left"); app.perform("tab_position:top")
        let created = (try? String(contentsOfFile: home + "/ajustes/config", encoding: .utf8)) ?? ""
        check("la configuración nueva, en inglés", created.hasPrefix("# antTerm configuration. Format") && created.contains("\n# tab-position = top\ntab-position = top\n"))

        // El idioma de la app no llega al shell
        let region = Command.run("/usr/bin/defaults", ["read", "-g", "AppleLocale"], in: "/").line.split(separator: "@").first ?? "", lang = "\(region).UTF-8"
        run("echo L:$LANG:"); wait("LANG sale de los ajustes del sistema") { shows("L:" + (access("/usr/share/locale/" + lang, R_OK) == 0 ? lang : "en_US.UTF-8") + ":") }

        // Pestañas y grupos, con la barra más estrecha
        app.reload(Config.parse(common + "tab-position = left\ntab-bar-width = 120\n")); app.perform("new_window"); pump(0.5)
        app.perform("new_tab"); pump(0.5); win.rename(ctl, "server"); win.setPinned(ctl, true)
        app.perform("new_tab"); pump(0.5); win.newGroup(ctl); pump(0.2); win.window?.makeFirstResponder(view)
        check("el grupo nace en inglés", win.groups.map(\.name) == ["Group"])
        clean("barra de pestañas", texts(win.bar))
        let event = NSEvent.mouseEvent(with: .rightMouseDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        func menus(_ v: NSView) -> [String] { (v.menu(for: event).map(titles) ?? []) + v.subviews.flatMap(menus) }
        clean("menús de la barra", menus(win.bar)); barShot("en-barra")
        run("echo hello; false"); wait("tarjeta con error") { layout().frames.count == 2 }
        run("sleep 9"); pump(0.5); key("\u{3}", 8, .control); wait("tarjeta interrumpida") { header(done().last!.card).contains("Interrupted") }
        app.perform("start_search"); pump(0.2); clean("ventana", texts(win.content)); view.endSearch(); windowShot("en-tarjetas")

        // Tareas e histórico
        try? "hello: ## Says hello\n\t@echo hi\n".write(toFile: home + "/tienda/Makefile", atomically: true, encoding: .utf8)
        app.perform("show_tasks"); let tasks = app.tasks!; wait("lista de tareas") { !tasks.model.rows.isEmpty }
        clean("ventana de tareas", [tasks.window!.title]); picture(tasks.window!.contentView!, "en-tareas")
        try? FileManager.default.removeItem(atPath: home + "/tienda/Makefile"); tasks.model.load(home + "/tienda"); wait("sin tareas") { tasks.model.isEmpty }
        picture(tasks.window!.contentView!, "en-tareas-vacio"); tasks.window!.close()
        app.perform("show_history")
        if let h = app.history {
            clean("ventana de histórico", [h.window!.title]); picture(h.window!.contentView!, "en-historico-vacio")
            h.window!.close(); win.window?.makeKeyAndOrderFront(nil); app.perform("new_split:right"); pump(0.5); win.remove(ctl); app.perform("show_history"); wait("una cerrada") { !h.model.days.isEmpty }
            clean("lista del histórico", h.model.days.flatMap { [$0.label] + $0.rows.map(\.detail) }); picture(h.window!.contentView!, "en-historico"); h.askClear(); wait("pregunta al vaciar") { h.window!.attachedSheet != nil }
            if let sheet = h.window!.attachedSheet { clean("pregunta al vaciar", texts(sheet.contentView!)); picture(sheet.contentView!, "en-pregunta"); h.window!.endSheet(sheet, returnCode: .alertSecondButtonReturn) }
            h.window!.close()
        } else { check("histórico", false) }

        // Panel Git: sus secciones, a lo ancho y a lo estrecho
        let work = home + "/shop", fake = home + "/gh"
        for (k, v) in ["GIT_CONFIG_GLOBAL": "/dev/null", "GIT_AUTHOR_NAME": "Ana", "GIT_AUTHOR_EMAIL": "a@example.com", "GIT_COMMITTER_NAME": "Ana", "GIT_COMMITTER_EMAIL": "a@example.com"] { setenv(k, v, 1) }
        let r = Command.run("/bin/sh", ["-c", """
        git init -q -b main && git remote add origin https://github.com/ana/shop.git
        c() { echo "$1" >> "$2"; git add -A; GIT_AUTHOR_DATE="$3" GIT_COMMITTER_DATE="$3" git commit -qm "$1"; }
        c 'First version' a.txt '2026-01-10T10:00:00Z'; git switch -qc _cart_; c 'Add cart' b.txt '2026-12-20T10:00:00Z'; c 'Add totals' b.txt "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
        git switch -q main; c 'Fix price' c.txt '2026-12-21T10:00:00Z'; git switch -q _cart_
        echo x >> b.txt; git add b.txt; echo y >> a.txt; echo z > '*new*.txt'
        """], in: { try? FileManager.default.createDirectory(atPath: work, withIntermediateDirectories: true); return work }()); check("repositorio \(r.err)", r.ok)
        try? """
        #!/bin/sh
        echo '{"number":12,"title":"Cart","state":"OPEN","url":"https://github.com/ana/shop/pull/12","isDraft":true,"baseRefName":"main","reviewDecision":"CHANGES_REQUESTED","statusCheckRollup":[{"conclusion":"SUCCESS","status":"COMPLETED"},{"conclusion":"FAILURE","status":"COMPLETED"},{"status":"IN_PROGRESS"}]}'
        """.write(toFile: fake, atomically: true, encoding: .utf8); chmod(fake, 0o755)
        let none = fake + "-sin-pr"; try? "#!/bin/sh\necho 'no pull requests found for branch' >&2; exit 1\n".write(toFile: none, atomically: true, encoding: .utf8); chmod(none, 0o755)
        let realGH = GitHubCLI.path; defer { GitHubCLI.path = realGH }
        for (name, width) in [("ancho", 460), ("estrecho", 280)] {
            app.reload(Config.parse(common + "git-panel-width = \(width)\n")); app.perform("new_window"); pump(0.5)
            var f = win.window!.frame; f.size.width = 1200; f.size.height = 760; win.window!.setFrame(f, display: true)
            GitHubCLI.path = nil
            run("cd ~/shop"); let g = ctl.git; wait("panel \(name)") { ctl.root.isSideVisible && g.snap.branch == "_cart_" && !g.rows.isEmpty }
            check("a su ancho", ctl.root.side.frame.width == CGFloat(width))
            g.selection = Set(g.snap.commits.prefix(1).map(\.id)); panelShot("en-git-grafo-\(name)"); g.selection = []
            g.tab = .changes; panelShot("en-git-cambios-\(name)")
            g.tab = .pr; panelShot("en-git-pr-sin-gh-\(name)")
            GitHubCLI.path = fake; g.reloadPR(); wait("PR") { if case .found = g.pr { return true }; return false }; panelShot("en-git-pr-\(name)")
            GitHubCLI.path = none; g.reloadPR(); wait("sin PR") { g.pr == .none }; panelShot("en-git-pr-nueva-\(name)")
        }
        let g = ctl.git
        _ = Command.run("/bin/sh", ["-c", "git reset -q --hard; git clean -qfd; git switch -qc clash main; echo other > b.txt; git add -A; git commit -qm Clash; git switch -q _cart_; git cherry-pick clash"], in: work)
        g.tab = .changes; g.refresh(); wait("conflicto") { g.snap.conflicts == 1 }; panelShot("en-git-conflicto")
        g.resolve(.abort); wait("pregunta al abortar") { win.window!.attachedSheet != nil }
        if let sheet = win.window!.attachedSheet { clean("pregunta al abortar", texts(sheet.contentView!)); win.window!.endSheet(sheet, returnCode: .alertSecondButtonReturn) }
        clean("problemas de configuración", { app.reload(Config.parse(common + "font-size = x\nfont-family = Nofont\n")); return app.problems }())
        app.reload(Config.parse(common)); app.perform("new_window"); pump(0.5); run("cd ~"); wait("fuera del repositorio") { ctl.git.repo == nil }
        if !ctl.root.isSideVisible { app.perform("toggle_git_panel") }; panelShot("en-git-sin-repo")
    }

    // MARK: Tareas del proyecto

    private func taskSteps() {
        let fm = FileManager.default, base = app.config, root = home + "/obra"
        func put(_ name: String, _ text: String) {
            let p = root + "/" + name
            try! fm.createDirectory(atPath: (p as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            try! text.write(toFile: p, atomically: true, encoding: .utf8)
        }
        put("Makefile", "saluda: ## Dice hola\n\t@echo hola-de-$(notdir $(CURDIR))\nespera:\n\t@sleep 30\n")
        put("justfile", "publica destino:\n    x\n"); put("web/Makefile", "web:\n\t@echo soy-$(notdir $(CURDIR))\n"); put("vacia/x", "")
        app.reload(Config.parse("confirm-close-surface = false\ngit-panel = hidden\ncommand-cards = true"))
        while win.tabs.count > 1 { win.remove(ctl) }
        app.perform("new_tab"); let first = ctl, pane = view
        func ready() -> Bool { view.session.withTerminal { $0.promptIsEmpty } }
        wait("prompt con tarjetas") { ready() }
        run("cd ~/obra; clear"); pump(0.4)
        key("r", 15, .command)
        let w = app.tasks!, m = w.model, panel = w.window!
        func names() -> [String] { m.rows.map(\.name) }
        func open() { app.testKeyWindow = nil; app.perform("show_tasks"); wait("lista") { !m.isLoading && !m.rows.isEmpty }; app.testKeyWindow = panel }
        func press(_ chars: String, _ code: UInt16, _ mods: NSEvent.ModifierFlags = []) {
            let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: mods, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: panel.windowNumber, context: nil,
                                     characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
            if mods.contains(.command), panel.performKeyEquivalent(with: e) || NSApp.mainMenu!.performKeyEquivalent(with: e) { return }
            panel.sendEvent(e)
        }
        func shotOf(_ name: String) {
            pump(0.4); let v = panel.contentView!
            if let b = v.bitmapImageRepForCachingDisplay(in: v.bounds) { v.cacheDisplay(in: v.bounds, to: b); try? b.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png")) }
        }
        wait("⌘R las enseña") { panel.isVisible && names() == ["saluda", "espera", "publica", "web"] }
        check("con su carpeta en el título", panel.title.hasPrefix("Tareas de ") && panel.title.hasSuffix("/obra"))
        app.testKeyWindow = panel
        check("la primera, elegida", m.current?.name == "saluda" && m.current?.detail == "Dice hola")
        panel.appearance = NSAppearance(named: .darkAqua); shotOf("tareas-oscuro"); panel.appearance = NSAppearance(named: .aqua); shotOf("tareas-claro"); panel.appearance = nil
        press("\u{F701}", 125); press("\u{F701}", 125); check("las flechas bajan", m.current?.name == "publica" && m.current?.text == "just publica ")
        press("\u{F700}", 126); check("y suben", m.current?.name == "espera")
        pump(0.2); (panel.firstResponder as? NSTextView)?.insertText("web", replacementRange: NSRange(location: NSNotFound, length: 0)); pump(0.2)
        check("se escribe en el buscador", m.query == "web" && names() == ["web"] && m.current?.command == "make -C web web")
        press("k", 40, .command); check("⌘K no llega al terminal", panel.isVisible)
        press("\u{1b}", 53); check("Escape vacía el buscador", m.query.isEmpty && panel.isVisible)
        m.query = "nada"; check("sin coincidencias", m.rows.isEmpty && m.current == nil); m.query = ""
        press("\u{1b}", 53); check("y después cierra", !panel.isVisible)

        // En el panel
        open(); press("\r", 36); wait("Intro la ejecuta en el panel") { shows("\nhola-de-obra") }
        check("sin abrir otra pestaña", win.tabs.count == 2 && view === pane && !panel.isVisible && win.window?.firstResponder === pane)
        wait("prompt") { ready() }
        open(); check("la última, delante", names() == ["saluda", "espera", "publica", "web"])
        m.query = "web"; press("\r", 36); wait("la de otra carpeta") { shows("\nsoy-web") }; wait("prompt") { ready() }
        check("sin cambiar de sitio", view.session.workingDirectory == resolved(root))
        open(); check("y ahora delante la otra", names() == ["web", "saluda", "espera", "publica"])
        m.query = "publica"; press("\r", 36); wait("con parámetros solo se escribe") { shows("just publica") }
        pump(0.3); check("sin ejecutar", !ready() && !view.session.isBusy && win.tabs.count == 2)

        // En otra pestaña
        open(); m.query = "saluda"; press("\r", 36); wait("con algo escrito, en otra pestaña") { ctl !== first && shows("\nhola-de-obra") }
        check("en la misma carpeta y con el teclado", win.tabs.count == 3 && view.session.workingDirectory == resolved(root) && win.window?.firstResponder === view)
        check("lo que había escrito sigue igual", pane.session.withTerminal { $0.screenText.contains("just publica") && !$0.screenText.contains("just publica make") })
        win.remove(ctl); win.select(first); key("u", 32, .control); wait("prompt") { ready() }
        open(); m.query = "saluda"; press("\r", 36, .command); wait("⌘Intro, siempre en otra") { ctl !== first && shows("\nhola-de-obra") }
        check("y no pone la pantalla completa", win.window?.styleMask.contains(.fullScreen) == false); win.remove(ctl); win.select(first)
        open(); m.query = "espera"; press("\r", 36); wait("en marcha") { view.session.isBusy }
        open(); m.query = "saluda"; press("\r", 36); wait("con un programa en marcha, en otra") { ctl !== first && shows("\nhola-de-obra") }
        check("el programa sigue", pane.session.isBusy); win.remove(ctl); win.select(first); key("c", 8, .control); wait("prompt") { ready() }
        // La carpeta cambia con la lista abierta
        open(); m.query = "saluda"; run("cd /tmp"); wait("prompt") { ready() }; press("\r", 36)
        wait("si el panel cambió de carpeta, en otra") { ctl !== first && shows("\nhola-de-obra") }; win.remove(ctl); win.select(first)

        // Sin tareas, y una lectura que llega tarde
        run("cd ~/obra/vacia/; clear"); pump(0.3); try? fm.removeItem(atPath: root + "/Makefile"); try? fm.removeItem(atPath: root + "/justfile")
        app.testKeyWindow = nil; app.perform("show_tasks"); wait("sin tareas lo dice") { m.isEmpty && m.rows.isEmpty }; shotOf("tareas-vacio")
        let own = m.find; m.find = { d in if d == "/lenta" { Thread.sleep(forTimeInterval: 0.5) }; return [ProjectTask.find(d).first].compactMap { $0 } }
        m.load("/lenta"); m.load(root); wait("la nueva") { names() == ["web"] }; pump(0.7); check("la lenta se descarta", names() == ["web"]); m.find = own
        app.testKeyWindow = panel; press("w", 13, .command); check("⌘W cierra las tareas y no el terminal", !panel.isVisible && win.tabs.count == 2)
        app.testKeyWindow = nil; win.remove(ctl); app.reload(base); try? fm.removeItem(atPath: root)
    }
    private func resolved(_ p: String) -> String { realpath(p, nil).map { p in defer { free(p) }; return String(cString: p) } ?? p }

    // MARK: Avisos

    private func noticeSteps() {
        let base = app.config, n = app.notifier; var sent: [(Notice, String)] = [], gone: [String] = [], front = true
        let own = (n.deliver, n.withdraw, n.isFront); defer { (n.deliver, n.withdraw, n.isFront) = own }
        n.deliver = { sent.append(($0, $1)) }; n.withdraw = { gone.append($0) }; n.isFront = { _ in front }
        app.reload(Config.parse("command-notifications-after = 1\nconfirm-close-surface = false\ngit-panel = hidden"))
        func ready(_ action: String) { app.perform(action); wait("shell listo") { shows("~ %") } }
        ready("new_tab"); let a = ctl; ready("new_tab"); let b = ctl; win.rename(b, "b"); let v = view, main = win
        run("sleep 1.1; echo fi''n"); wait("acaba a la vista") { shows("\nfin") }; pump(0.3)
        check("lo que se mira no avisa", sent.isEmpty && b.mark == nil)

        run("sleep 1.1; false"); win.select(a); wait("en otra pestaña, avisa") { sent.count == 1 }
        check("dice que falló, cuánto y dónde", sent.first.map { $0.0.title == "✗ sleep 1.1; false" && $0.0.body.hasPrefix("Falló (1) · 1 s · b · ") && $0.1 == v.id } == true && b.mark == .failed)
        let item = win.bar.subviews.first!.subviews.first { ($0.accessibilityLabel() ?? "").hasPrefix("b, ") }
        check("el lector de pantalla también lo dice", item?.accessibilityLabel()?.hasSuffix(", falló") == true); barShot("avisos-arriba")
        a.mark = .done; app.perform("tab_position:left"); barShot("avisos-vertical"); app.perform("tab_position:top"); a.mark = nil
        win.select(b); check("mirarla quita la marca y retira el aviso", b.mark == nil && gone == [v.id])

        run("sleep 1.1"); front = false; wait("con otra app delante, avisa") { sent.count == 2 }; check("y dice que terminó", b.mark == .done && sent.last?.0.title == "✓ sleep 1.1")
        front = true; main.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification)); check("al volver se quita", b.mark == nil && gone.count == 2)

        run("sleep 1.1"); front = false; wait("otra vez con otra app delante") { sent.count == 3 }
        main.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification)); front = true
        app.applicationDidBecomeActive(Notification(name: NSApplication.didBecomeActiveNotification)); check("también si la ventana recibe el teclado antes que la app", b.mark == nil && gone.count == 3); sent.removeLast()

        // Pulsar el aviso
        ready("new_split:right"); let other = view
        b.focus(v); run("sleep 1.1"); b.focus(other); win.select(a); wait("avisa el panel de la izquierda") { sent.count == 3 }
        app.perform("new_window"); pump(0.5); let second = win; main.window?.miniaturize(nil); pump(0.8)
        n.open(sent.last?.1 ?? ""); wait("vuelve la ventana") { main.window?.isMiniaturized == false }
        check("pulsarlo lleva a su pestaña y su panel", main.current === b && b.active === v && b.mark == nil)
        n.open("ya no existe"); check("y si ya no existe, no pasa nada", main.current === b)
        second.window?.close(); pump(0.2)

        // Programas
        run("sleep 0.4; for i in {1..20}; do printf '\\e]9;n%s\\a' $i; done"); win.select(a)
        wait("un programa pide un aviso") { sent.count == 4 }; check("el primero, al momento", sent.last?.0.body == "n1" && sent.last?.0.title == "b" && b.mark == .asked)
        pump(1); check("los demás esperan", sent.count == 4)
        wait("y sale solo el último") { sent.count == 5 }; check("con su texto", sent.last?.0.body == "n20")
        v.session.write("printf '\\e]777;notify;T;tarde\\a'\r"); pump(0.5); check("en espera", sent.count == 5)
        let on = app.config; app.reload(Config.parse("command-notifications = false\nprogram-notifications = false\nconfirm-close-surface = false"))
        check("desactivarlos quita las marcas", b.mark == nil); pump(5); check("y lo que esperaba no sale", sent.count == 5); app.reload(on)
        v.session.write("printf '\\e]9;y\\a'\r"); wait("al activarlos vuelven") { sent.count == 6 }; sent.removeLast()
        v.session.write("printf '\\e]9;tarde\\a'\r"); pump(0.5); check("de nuevo en espera", sent.count == 5)
        b.close(v); check("cerrar el panel retira su aviso", gone.last == v.id)
        app.reload(Config.parse("command-notifications = false\nprogram-notifications = false\nconfirm-close-surface = false")); b.mark = nil
        other.session.write("printf '\\e]9;x\\a'; sleep 1.1\r"); pump(5.3)
        check("ni lo pendiente ni lo desactivado avisan", sent.count == 5 && b.mark == nil)
        app.reload(base); win.remove(b); win.remove(a)
    }

    // MARK: Pestañas

    private func barMouse(_ type: NSEvent.EventType, _ p: NSPoint, clicks: Int = 1, to target: NSView? = nil) -> NSView? {
        let w = win.window!, at = win.bar.convert(p, to: nil)
        let e = NSEvent.mouseEvent(with: type, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
        guard let v = target ?? w.contentView!.hitTest(w.contentView!.superview!.convert(at, from: nil)) else { return nil }
        switch type {
        case .leftMouseDown: v.mouseDown(with: e)
        case .leftMouseDragged: v.mouseDragged(with: e)
        default: v.mouseUp(with: e)
        }
        return v
    }
    private func middle(_ t: TerminalTab) -> NSPoint { let f = win.bar.frame(of: t); return NSPoint(x: f.midX, y: f.midY) }
    private func click(_ t: TerminalTab, times: Int = 1) {
        for n in 1...times { let p = middle(t), v = barMouse(.leftMouseDown, p, clicks: n); _ = barMouse(.leftMouseUp, p, to: v) }
    }
    /// La ventana entera, sin los terminales, que dibuja Metal.
    private func windowImage() -> NSBitmapImageRep {
        win.content.layoutSubtreeIfNeeded()
        let v = win.content, k = win.window!.backingScaleFactor
        let r = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(v.bounds.width * k), pixelsHigh: Int(v.bounds.height * k), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                 colorSpaceName: .calibratedRGB, bytesPerRow: 0, bitsPerPixel: 0)!.retagging(with: .sRGB)!
        r.size = v.bounds.size
        v.cacheDisplay(in: v.bounds, to: r); return r
    }
    private func barShot(_ name: String) { pump(0.6); try? windowImage().representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir + "/\(name).png")) }
    private func field() -> NSTextView? { win.window?.firstResponder as? NSTextView }
    private func write(_ s: String) { field()?.selectAll(nil); field()?.insertText(s, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    private func names(_ c: TerminalWindowController) -> [String?] { c.tabs.map(\.name) }

    private func tabSteps() {
        let fm = FileManager.default, original = ctl, settings = home + "/ajustes/config"
        app.perform("reset"); run("cd ~; clear"); pump(0.3)
        check("arriba y con una pestaña no hay barra", win.bar.isHidden && win.content.pages.frame == win.content.bounds)
        app.perform("tab_color:red"); check("con color sí", !win.bar.isHidden); app.perform("tab_color:none"); check("y sin él se va", win.bar.isHidden)

        // Orden y pestaña nueva
        app.perform("new_tab"); wait("segunda") { shows("ant%") }; let a = ctl; win.rename(a, "a")
        app.perform("toggle_tab_pin"); check("fijar la lleva al principio", win.tabs[0] === a && a.pinned)
        app.perform("new_tab"); wait("tercera") { shows("ant%") }; let b = ctl; win.rename(b, "b")
        check("la nueva va detrás de las fijadas", names(win) == ["a", "b", nil])
        check("una fijada queda guardada", Tabs.load().map(\.name) == ["a"])

        // Oculta pero viva
        run("sleep 0.6; echo OCULTA; cd /usr/lib"); win.select(original); pump(1.6)
        check("una pestaña oculta sigue trabajando", b.active!.session.withTerminal { $0.screenText.contains("\nOCULTA") } && b.automaticTitle.contains("/usr/lib"))
        win.select(a); run("cd /usr/lib"); wait("la carpeta de la fijada se recuerda") { Tabs.load().first?.directory == "/usr/lib" }

        // Las tres posiciones
        for p in ["left", "right", "top"] {
            app.perform("tab_position:" + p); pump(0.1)
            let bar = win.bar.frame, pages = win.content.pages.frame
            check("posición \(p): barra y terminal no se pisan", !bar.isEmpty && !pages.isEmpty && !bar.intersects(pages) && view.frame.width <= pages.width)
            check("y está en su sitio", p == "left" ? bar.maxX < pages.minX : p == "right" ? bar.minX > pages.maxX : bar.maxY < pages.minY)
            check("queda en la configuración", (try? String(contentsOfFile: settings, encoding: .utf8))?.contains("\ntab-position = \(p)\n") == true)
        }
        check("con el resto del ejemplo", (try? String(contentsOfFile: settings, encoding: .utf8))?.contains("# font-family = Menlo") == true)
        check("en español", (try? String(contentsOfFile: settings, encoding: .utf8))?.hasPrefix("# Configuración de antTerm.") == true)
        chmod(settings, 0o444); app.perform("tab_position:left")
        check("de solo lectura: cambia igualmente y no se toca", win.content.position == .left && Config.load().tabPosition == "top"); chmod(settings, 0o644)

        // Ratón: elegir, renombrar y arrastrar
        click(b); check("clic elige", ctl === b && view.window?.firstResponder === view)
        let before = view.session.withTerminal { $0.screenText }
        click(b, times: 2); check("doble clic edita el nombre", win.bar.renaming === b && field() != nil)
        write("servidor"); key("\r", 36); pump(0.3)
        check("Intro lo guarda", b.name == "servidor" && win.window?.title == "servidor" && win.bar.renaming == nil)
        check("y el shell no recibe nada", view.session.withTerminal { $0.screenText } == before && view.window?.firstResponder === view)
        app.perform("rename_tab"); write("otro"); key("\u{1b}", 53); check("Escape lo deja como estaba", b.name == "servidor" && win.bar.renaming == nil)
        app.perform("rename_tab"); write("  "); key("\r", 36); check("vacío recupera el automático", b.name == nil && b.title.contains("/usr/lib"))
        app.perform("rename_tab"); write("al salir"); click(a); check("perder el foco guarda", b.name == "al salir" && ctl === a)
        app.perform("new_tab"); wait("cuarta") { shows("ant%") }; let gone = ctl
        app.perform("rename_tab"); write("x"); win.remove(gone); pump(0.2); check("cerrar mientras se edita", win.tabs.count == 3 && win.bar.renaming == nil)
        app.perform("new_tab"); wait("quinta") { shows("ant%") }; run("sleep 0.6; exit"); win.bar.beginRename(b); write("a medias")
        wait("la pestaña actual termina mientras se edita otra") { win.tabs.count == 3 }; pump(0.2)
        check("y no quita el foco al nombre", win.bar.renaming === b && field() != nil)
        key("\u{1b}", 53); check("que después vuelve al terminal", view.window?.firstResponder === view)
        // Un shell que falla al abrir: la tecla que pide el aviso cierra la pestaña, pero no la olvida.
        let good = app.config; app.reload(Config.parse("command = /usr/bin/false\ntab-position = left"))
        app.perform("new_tab"); win.rename(ctl, "sin shell"); win.setPinned(ctl, true); let broken = ctl
        wait("un shell que falla se queda a la vista") { broken.active!.hasExited }
        if ctl === broken { key("x", 7) }
        check("al cerrarla sigue guardada", win.tabs.count == 3 && Tabs.load().contains { $0.name == "sin shell" })
        app.perform("new_tab"); win.rename(ctl, "otra"); win.setPinned(ctl, true); wait("otra igual") { ctl.active!.hasExited }
        win.remove(ctl); check("pero cerrarla a propósito la olvida", !Tabs.load().contains { $0.name == "otra" })
        app.reload(good); app.unpark("sin shell"); win.select(a)
        win.rename(original, "o"); win.rename(b, "b")
        let v = barMouse(.leftMouseDown, middle(original)); _ = barMouse(.leftMouseDragged, middle(b), to: v); _ = barMouse(.leftMouseDragged, NSPoint(x: 20, y: 1), to: v); _ = barMouse(.leftMouseUp, .zero, to: v)
        check("arrastrar no entra en las fijadas", names(win) == ["a", "o", "b"])

        // Color
        win.select(a); win.setColor(a, TabColor("red")); win.setColor(b, TabColor("blue")); win.setPinned(original, true)
        let strip = { () -> UInt32 in
            let f = self.win.bar.convert(self.win.bar.frame(of: a), to: self.win.content), r = self.windowImage(), k = CGFloat(r.pixelsWide) / self.win.content.bounds.width
            let c = r.colorAt(x: Int((f.minX + 9) * k), y: Int((f.minY + 4) * k))!.usingColorSpace(.sRGB)!
            return UInt32((c.redComponent * 255).rounded()) << 16 | UInt32((c.greenComponent * 255).rounded()) << 8 | UInt32((c.blueComponent * 255).rounded())
        }
        // Con margen: la captura pasa por el perfil de color de la pantalla.
        let near = { (x: UInt32, y: UInt32) in [16, 8, 0].allSatisfy { abs(Int(x >> $0 & 0xFF) - Int(y >> $0 & 0xFF)) < 26 } }
        let red = strip(), tint = TabLook(background: win.bar.base, color: 0xF07178, selected: true).fill; check(String(format: "teñida del color del tema (%06x, %06x)", red, tint), near(red, tint))
        barShot("pestanas-izquierda"); app.perform("tab_position:right"); barShot("pestanas-derecha"); app.perform("tab_position:top"); barShot("pestanas-arriba")
        app.perform("tab_position:left"); let dark = app.config; app.reload(Config.parse("theme = ant-light\ntab-position = left\ncommand-cards = false")); barShot("pestanas-claro"); app.reload(dark)
        app.perform("tab_color:none"); check("sin color no se tiñe", !near(strip(), tint))

        // La elegida se ve aunque no quepan todas
        app.perform("tab_position:top"); let whole = win.window!.frame; var tight = whole; tight.size.width = 300; win.window!.setFrame(tight, display: true)
        win.select(win.tabs.last!); app.perform("new_tab"); pump(0.3); let f = win.bar.frame(of: ctl)
        check("la pestaña elegida queda a la vista", f.minX >= -1 && f.maxX <= win.bar.bounds.maxX + 1)
        win.remove(ctl); win.window!.setFrame(whole, display: true); app.perform("tab_position:left"); win.select(a)

        // Ventana estrecha
        let wide = win.window!.frame; var small = wide; small.size.width = 300; win.window!.setFrame(small, display: true); pump(0.1)
        check("el terminal conserva 160 puntos", view.frame.width >= 160 && win.bar.frame.width >= 100); win.window!.setFrame(wide, display: true)

        // Cerrar una fijada pregunta
        win.setPinned(original, false); app.perform("close_tab"); wait("cerrar una fijada pregunta") { win.window?.attachedSheet != nil }
        check("y no la cierra", win.tabs.contains { $0 === a }); win.window!.endSheet(win.window!.attachedSheet!, returnCode: .alertSecondButtonReturn); pump(0.4)
        app.perform("close_surface"); wait("con el atajo del panel, también") { win.window?.attachedSheet != nil }
        win.window!.endSheet(win.window!.attachedSheet!, returnCode: .alertFirstButtonReturn); wait("al confirmar se cierra y se olvida") { win.tabs.count == 2 && Tabs.load().isEmpty }

        // Dos ventanas con fijadas; cerrar una no las pierde
        win.select(b); win.setPinned(b, true); let one = win
        app.perform("new_window"); pump(0.5); let c = ctl; win.rename(c, "c"); win.setPinned(c, true); win.setColor(c, TabColor("green"))
        check("se guardan las de todas", Set(Tabs.load().map(\.name)) == ["b", "c"])
        win.window?.close(); pump(0.2); one.rename(b, "b2")
        check("cerrar una ventana no las olvida", app.windows.count == 1 && Set(Tabs.load().map(\.name)) == ["b2", "c"])
        // Al cerrar todas y abrir otra, vuelven
        let folder = home + "/borrada"; try? fm.createDirectory(atPath: folder, withIntermediateDirectories: true)
        win.select(b); pump(0.2); run("cd ~/borrada"); wait("carpeta que se borrará") { Tabs.load().contains { $0.directory == folder } }
        win.window?.close(); pump(0.2); try? fm.removeItem(atPath: folder)
        check("sin ventanas siguen guardadas", app.windows.isEmpty && Tabs.load().count == 2)
        app.perform("new_window"); pump(0.8)
        check("vuelven, con una normal activa", names(win) == ["c", "b2", nil] && win.tabs[0].color?.id == "green" && win.tabs[0].pinned && win.tabs[1].pinned && ctl === win.tabs[2] && !ctl.pinned)
        win.select(win.tabs[1]); wait("si la carpeta no existe, en la de inicio") { ctl.active?.session.workingDirectory == app.config.workingDirectory ?? home }
        let b2 = { Tabs.load().first { $0.name == "b2" }?.directory }
        pump(0.3); win.setColor(ctl, TabColor("blue")); check("pero se recuerda la suya, por si vuelve", b2() == folder)
        run("cd /usr/bin"); wait("hasta que se va a otra") { b2() == "/usr/bin" }
        run("exit"); wait("exit en una fijada la olvida") { win.tabs.count == 2 && Tabs.load().map(\.name) == ["c"] }
        win.remove(win.tabs[0]); check("no queda ninguna", Tabs.load().isEmpty && win.tabs.count == 1)

        app.perform("tab_position:top"); pump(0.1); check("como al principio", win.bar.isHidden)
        run("cd /usr/lib"); pump(0.3)
    }

    // MARK: Grupos y rama

    private func header(_ key: String, _ type: NSEvent.EventType = .leftMouseDown, clicks: Int = 1, to v: NSView? = nil) -> NSView? {
        let f = win.bar.frame(ofGroup: key); return barMouse(type, NSPoint(x: f.midX, y: f.midY), clicks: clicks, to: v)
    }
    private func clickHeader(_ key: String, times: Int = 1) { for n in 1...times { _ = header(key, .leftMouseUp, clicks: n, to: header(key, clicks: n)) } }
    private func drag(from a: NSPoint, to b: NSPoint, drop: Bool = true) -> NSView? {
        let v = barMouse(.leftMouseDown, a); _ = barMouse(.leftMouseDragged, b, to: v)
        if drop { _ = barMouse(.leftMouseUp, b, to: v) }
        return v
    }
    private func tab(_ n: String) -> TerminalTab { win.tabs.first { $0.name == n }! }
    private func open(_ n: String, _ dir: String) { app.perform("new_tab"); wait("abre \(n)") { shows("ant%") || shows(" %") }; win.rename(ctl, n); run("cd \(dir)"); let t = ctl; wait("\(n) en \(dir)") { t.active!.session.workingDirectory?.hasSuffix(dir.replacingOccurrences(of: "~", with: "")) == true } }

    private func groupSteps() {
        let settings = home + "/ajustes/config"
        run("cd ~"); app.perform("tab_position:left"); win.rename(ctl, "x")
        open("a", "~/tienda"); open("b", "~/proyectos/tienda-online"); open("c", "~/tienda")
        // Rama
        wait("la rama de cada pestaña, también ocultas") { tab("a").detail == ("main", true) && tab("b").detail == ("feature/new_changes", true) }
        wait("sin repositorio, la carpeta") { tab("x").detail.text.hasSuffix((home as NSString).lastPathComponent) && !tab("x").detail.isBranch }
        check("cada fila tiene dos líneas", win.bar.frame(of: tab("a")).height == 44)
        try? "ref: refs/heads/otra\n".write(toFile: home + "/tienda/.git/HEAD", atomically: true, encoding: .utf8)
        tab("a").refreshPlace(); wait("cambia al cambiar de rama") { tab("a").detail.text == "otra" }
        try? "0123456789abcdef0123456789abcdef01234567\n".write(toFile: home + "/tienda/.git/HEAD", atomically: true, encoding: .utf8)
        win.select(tab("a")); run("true"); wait("al acabar un comando, y sin rama el hash") { tab("a").detail.text == "0123456" }
        try? "ref: refs/heads/main\n".write(toFile: home + "/tienda/.git/HEAD", atomically: true, encoding: .utf8)
        tab("a").refreshPlace(); tab("c").refreshPlace(); wait("vuelve") { tab("a").detail.text == "main" && tab("c").detail.text == "main" }
        // Un disco que no responde
        let real = TerminalTab.findPlace, gate = DispatchSemaphore(value: 0), calls = OSAllocatedUnfairLock(initialState: 0)
        TerminalTab.findPlace = { d in guard d.hasSuffix("tienda-online") else { return real(d) }; calls.withLock { $0 += 1 }; gate.wait(); return nil }
        for _ in 0..<5 { tab("b").refreshPlace(); pump(0.25) }
        check("con el disco colgado, una lectura y lo último que se supo", calls.withLock { $0 } == 1 && tab("b").detail.text == "feature/new_changes")
        TerminalTab.findPlace = real; gate.signal(); wait("y se recupera") { tab("b").place != nil }; pump(0.5); check("con su rama", tab("b").detail.text == "feature/new_changes")

        // A mano
        check("sin grupos no hay cabeceras", win.groups.isEmpty && names(win) == ["x", "a", "c", "b"] || names(win) == ["x", "a", "b", "c"])
        win.select(tab("a")); app.perform("new_tab_group")
        check("nuevo grupo pide su nombre", win.bar.renamingGroup == "Grupo" && field() != nil); write(" api\tuno "); key("\r", 36); pump(0.2)
        check("y lo toma limpio", win.groups.map(\.key) == ["api uno"] && tab("a").group == "api uno" && view.window?.firstResponder === view)
        win.renameGroup("api uno", to: "api"); win.setGroup(tab("b"), "api")
        check("orden: sueltas y luego grupos", names(win) == ["x", "c", "a", "b"])
        app.perform("new_tab"); wait("nueva en el grupo") { shows("%") }; check("la nueva nace en el grupo de la actual", ctl.group == "api"); win.remove(ctl)
        win.setPinned(tab("b"), true); check("fijada dentro del grupo va primero", names(win) == ["x", "c", "b", "a"])
        check("y se guarda con él", Tabs.load().first?.group == "api")
        // Plegar
        win.select(tab("x")); clickHeader("api"); check("clic pliega", win.groups[0].folded && win.groups[0].count == 2 && win.bar.frame(of: tab("a")).isEmpty)
        check("y se recuerda", Tabs.load().first?.folded == true)
        tab("a").mark = .failed; tab("b").mark = .done; win.bar.reload(); check("enseña la peor marca", win.groups[0].mark == .failed)
        tab("a").mark = nil; tab("b").mark = nil
        app.perform("goto_tab:4"); check("los atajos llegan a las escondidas, y la elegida se ve", ctl === tab("a") && !win.bar.frame(of: ctl).isEmpty && win.groups[0].folded)
        barShot("grupos-plegado")
        app.perform("toggle_tab_group"); check("la acción despliega", !win.groups[0].folded)
        win.toggleFold("api"); clickHeader("api", times: 2); check("doble clic renombra sin cambiar el plegado", win.bar.renamingGroup == "api" && win.groups[0].folded)
        write("  "); key("\r", 36); check("vacío deja el que tenía", win.groups[0].key == "api" && win.bar.renamingGroup == nil); win.toggleFold("api")
        // Ratón
        let mid = { (n: String) in self.middle(self.tab(n)) }
        _ = drag(from: mid("c"), to: NSPoint(x: 20, y: mid("a").y + 5)); check("arrastrar a un grupo la mete", tab("c").group == "api" && names(win) == ["x", "b", "a", "c"])
        _ = drag(from: mid("c"), to: NSPoint(x: 20, y: mid("x").y + 16)); check("y fuera la saca", tab("c").group == nil && names(win) == ["x", "c", "b", "a"])
        _ = drag(from: mid("a"), to: NSPoint(x: 20, y: 1)); check("también por encima de todo", tab("a").group == nil && names(win).first == "a")
        win.setGroup(tab("a"), "api"); win.setGroup(tab("c"), "web"); check("dos grupos", win.groups.map(\.key) == ["api", "web"])
        // Soltar en el centro de otra: grupo nuevo con las dos, y nada cambia hasta soltar
        win.setGroup(tab("c"), nil); win.select(tab("c")); let still = names(win)
        let hold = drag(from: mid("c"), to: mid("x"), drop: false); let over = win.bar.markerFrame
        check("sobre otra se resalta y nada se mueve", names(win) == still && tab("c").group == nil && over.height > 30); barShot("arrastre-agrupar")
        _ = barMouse(.leftMouseDragged, NSPoint(x: 20, y: mid("x").y - 18), to: hold); check("entre dos, una línea", win.bar.markerFrame.height == 2); barShot("arrastre-ordenar")
        _ = barMouse(.leftMouseDragged, mid("x"), to: hold); _ = barMouse(.leftMouseUp, mid("x"), to: hold)
        check("al soltar, grupo con las dos y el nombre listo", tab("x").group == "Grupo" && tab("c").group == "Grupo" && win.bar.renamingGroup == "Grupo" && field() != nil && win.bar.markerFrame == .zero)
        write("juntas"); key("\r", 36); check("que se escribe sin más", win.groups.last?.key == "juntas" && win.groups.last?.count == 2)
        // Sobre la cabecera de uno plegado
        win.select(tab("x")); win.toggleFold("api"); let into = win.bar.frame(ofGroup: "api"); _ = drag(from: mid("x"), to: NSPoint(x: 20, y: into.midY))
        check("sobre la cabecera, entra", tab("x").group == "api" && win.isFolded("api")); win.toggleFold("api")
        win.setGroup(tab("x"), nil); win.setGroup(tab("c"), "web")
        let web = win.bar.frame(ofGroup: "web"), api = win.bar.frame(ofGroup: "api")
        _ = drag(from: NSPoint(x: web.midX, y: web.midY), to: NSPoint(x: 20, y: api.midY)); check("arrastrar la cabecera mueve el grupo", win.groups.map(\.key) == ["web", "api"] && !win.groups[0].folded)
        win.select(tab("x")); win.setColor(tab("a"), TabColor("green")); barShot("grupos-a-mano")
        for p in ["top", "right", "left"] { app.perform("tab_position:" + p); barShot("grupos-\(p)"); check("\(p): cabeceras a la vista", !win.bar.frame(ofGroup: "web").isEmpty && !win.bar.frame(of: tab("a")).isEmpty) }
        win.setColor(tab("a"), nil)
        // Nombres repetidos o raros
        win.renameGroup("web", to: "api"); check("con el nombre de otro se unen", win.groups.map(\.key) == ["api"] && win.groups[0].count == 3)
        let odd = "../\u{202e}<b>\"" + String(repeating: "ñ", count: 300); win.renameGroup("api", to: odd); let k = win.groups[0].key
        check("un nombre raro no rompe nada", win.groups.count == 1 && k.count < 200 && Tabs.load().first?.group == k && win.bar.frame(ofGroup: k).height == 28); win.renameGroup(k, to: "api")
        // Cerrar la elegida de un grupo plegado, y luego la última
        win.toggleFold("api"); win.setGroup(tab("c"), nil); win.select(tab("a")); win.remove(ctl); check("cerrar la elegida de un grupo plegado", ctl.key == nil || !win.bar.frame(of: ctl).isEmpty)
        win.setPinned(tab("b"), false); win.setGroup(tab("c"), "solo"); win.toggleFold("solo"); win.remove(tab("c")); win.select(tab("b"))
        check("el grupo se va con su última pestaña", win.groups.map(\.key) == ["api"])
        win.select(tab("b"))
        open("a", "~/tienda"); open("c", "~/tienda"); win.setGroup(tab("a"), "api"); win.setGroup(tab("c"), nil)

        // Por repositorio
        app.perform("tab_groups:repository"); wait("agrupa por repositorio") { win.groups.map(\.name).sorted() == ["tienda", "tienda-online"] && tab("x").key == nil }
        check("queda en la configuración", (try? String(contentsOfFile: settings, encoding: .utf8))?.contains("\ntab-groups = repository\n") == true)
        check("los puestos a mano se conservan", tab("a").group == "api")
        let shop = tab("a").key!, before = names(win)
        app.perform("new_tab_group"); app.perform("ungroup_tab"); win.bar.beginRename(group: shop); check("no se renombran ni se deshacen", win.bar.renamingGroup == nil && names(win) == before)
        _ = drag(from: mid("a"), to: NSPoint(x: 20, y: mid("x").y)); check("ni se sacan arrastrando", tab("a").key == shop)
        barShot("grupos-repositorio")
        // `cd` durante un nombre y durante un arrastre
        win.select(tab("c")); run("sleep 0.5; cd ~/proyectos/tienda-online"); win.bar.beginRename(tab("x")); write("equis")
        wait("cd mientras se escribe") { tab("c").place?.root.hasSuffix("tienda-online") == true }
        check("no mueve nada ni quita el campo", tab("c").key == shop && field()?.string == "equis"); key("\r", 36)
        check("al acabar, sí", tab("c").key != shop && tab("equis").key == nil); win.rename(tab("equis"), "x")
        win.select(tab("c")); run("sleep 0.5; cd ~"); let f = mid("a"), held = drag(from: f, to: NSPoint(x: f.x, y: f.y + 6), drop: false)
        wait("cd mientras se arrastra") { tab("c").place == nil }; check("espera", tab("c").key != nil)
        _ = barMouse(.leftMouseUp, f, to: held); check("al soltar queda suelta", tab("c").key == nil)
        app.perform("tab_groups:manual"); check("al volver, los de antes", win.groups.map(\.key) == ["api"] && tab("a").group == "api")
        check("menú: marca el modo activo", app.validateMenuItem({ let i = NSMenuItem(); i.representedObject = "tab_groups:manual"; _ = app.validateMenuItem(i); return i }()))
        // Fijadas con grupo plegado, entre ventanas; y un archivo dañado
        win.setPinned(tab("a"), true); win.select(tab("x")); if !win.groups[0].folded { win.toggleFold("api") }; win.window?.close(); pump(0.2)
        app.perform("new_window"); pump(0.8); check("vuelve en su grupo y plegado", win.groups.map(\.key) == ["api"] && win.groups[0].folded && win.tabs.contains { $0.name == "a" && $0.pinned })
        let path = home + "/.local/state/antterm/tabs"; let good = try? String(contentsOfFile: path, encoding: .utf8)
        try? "\u{0}\tbasura\n\n1\t2\t3\t4\t5\n".appending(good ?? "").write(toFile: path, atomically: true, encoding: .utf8)
        check("un archivo dañado no impide leer el resto", good != nil && Tabs.load().contains { $0.name == "a" && $0.group == "api" }); try? good?.write(toFile: path, atomically: true, encoding: .utf8)
        // Cerrar el grupo
        win.closeGroup("api"); wait("cerrar el grupo con una fijada pregunta") { win.window?.attachedSheet != nil }
        win.window!.endSheet(win.window!.attachedSheet!, returnCode: .alertFirstButtonReturn); wait("y lo cierra entero") { win.groups.isEmpty && Tabs.load().isEmpty }
        for t in win.tabs.dropFirst() { win.remove(t) }
        win.rename(ctl, ""); app.perform("tab_position:top"); pump(0.1); check("como antes de los grupos", win.bar.isHidden && win.tabs.count == 1)
        run("cd /usr/lib"); pump(0.3)
    }

    private func groupEdgeSteps() {
        func add(_ n: String, _ g: String?) { app.perform("new_tab"); wait("abre \(n)") { shows("%") }; win.rename(ctl, n); win.setGroup(ctl, g) }
        app.perform("tab_position:left"); win.rename(ctl, "x"); add("a1", "A"); add("b1", "B"); add("c1", "C")
        // Un clic no mueve nada bajo el puntero hasta soltar
        win.select(tab("a1")); win.toggleFold("A"); let f = win.bar.frame(of: tab("b1")), c = win.bar.frame(ofGroup: "C"), p = NSPoint(x: f.midX, y: f.minY + 5)
        let v = barMouse(.leftMouseDown, p); check("al pulsar elige, y la barra no se mueve", ctl === tab("b1") && win.bar.frame(ofGroup: "C") == c)
        _ = barMouse(.leftMouseDragged, NSPoint(x: p.x + 5, y: p.y), to: v); _ = barMouse(.leftMouseUp, p, to: v)
        check("un temblor no la cambia de grupo", tab("b1").group == "B"); check("al soltar se esconde la otra", win.isTucked(tab("a1")) && win.bar.frame(ofGroup: "C").minY < c.minY)
        // Doble clic con la barra arriba, donde plegar mueve la cabecera
        win.toggleFold("A"); add("a2", "A"); add("a3", "A"); win.select(tab("x")); app.perform("tab_position:top")
        let whole = win.window!.frame; var tight = whole; tight.size.width = 620; win.window!.setFrame(tight, display: true); pump(0.1)
        let h = win.bar.frame(ofGroup: "A"), q = NSPoint(x: h.midX, y: h.midY)
        for n in 1...2 { let v = barMouse(.leftMouseDown, q, clicks: n); _ = barMouse(.leftMouseUp, q, clicks: n, to: v); pump(0.05) }
        check("doble clic renombra esa cabecera aunque se mueva", win.bar.renamingGroup == "A" && win.bar.renaming == nil && !win.isFolded("A")); win.bar.endRename(save: false)
        win.window!.setFrame(whole, display: true); app.perform("tab_position:left")
        for n in ["a2", "a3"] { win.remove(tab(n)) }
        // Un grupo que se vacía arrastrando no deja su plegado
        win.select(tab("c1")); win.toggleFold("C"); win.drop(tab("c1"), at: 0, in: nil); win.setGroup(tab("c1"), "C"); check("un grupo nuevo no nace plegado", !win.isFolded("C"))
        // Sacarla mientras se escribe el nombre de su grupo
        win.select(tab("x")); win.newGroup(tab("x")); app.perform("ungroup_tab"); check("sin grupo no queda el campo", win.bar.renamingGroup == nil && field() == nil)
        win.select(tab("x")); win.setGroup(tab("x"), nil)
        // El orden de los grupos no cambia al entrar otra
        app.perform("new_tab"); wait("abre b2") { shows("%") }; win.rename(ctl, "b2"); win.setGroup(ctl, "B"); let b2 = ctl; win.select(tab("x")); let i = win.tabs.firstIndex { $0 === b2 }!
        check("b2 al final de su grupo", names(win) == ["x", "a1", "b1", "b2", "c1"] && i == 3)
        let t = try! TerminalTab(config: app.config, directory: nil); t.name = "b3"; t.group = "B"; win.insert(t)
        check("reabrir una no adelanta su grupo", win.groups.map(\.key) == ["A", "B", "C"] && names(win) == ["x", "a1", "b1", "b2", "b3", "c1"])
        for n in ["a1", "b1", "b2", "b3", "c1"] { win.remove(tab(n)) }
        open("p", "~/tienda"); open("q", "~/proyectos/tienda-online"); app.perform("tab_groups:repository")
        wait("dos repositorios") { win.groups.map(\.name) == ["tienda", "tienda-online"] }
        win.select(tab("x")); wait("x suelta") { tab("x").place == nil && tab("x").key == nil }; run("cd ~/proyectos/tienda-online"); wait("x entra") { tab("x").key == tab("q").key }
        check("cd no adelanta el grupo", names(win) == ["p", "q", "x"] && win.groups.map(\.name) == ["tienda", "tienda-online"])
        app.perform("tab_groups:manual"); for n in ["p", "q"] { win.remove(tab(n)) }
        win.rename(ctl, ""); app.perform("tab_position:top"); run("cd /usr/lib"); pump(0.3); check("todo como estaba", win.tabs.count == 1 && win.bar.isHidden)
    }

    /// Rutas de archivo, con un editor de mentira que apunta lo que recibe.
    private func placeSteps() {
        let fm = FileManager.default, dir = home + "/tienda", log = home + "/abierto", fake = home + "/editor"
        func script(_ p: String, _ s: String) { try? s.write(toFile: p, atomically: true, encoding: .utf8); try? fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: p) }
        func opened() -> String { defer { try? fm.removeItem(atPath: log) }; return (try? String(contentsOfFile: log, encoding: .utf8)) ?? "" }
        func opens(_ what: String, _ want: String) { wait(what) { (try? String(contentsOfFile: log, encoding: .utf8)) == want }; _ = opened() }
        script(fake, "#!/bin/sh\nprintf '%s\\n' \"$@\" > '\(log).n' && mv '\(log).n' '\(log)'\n")
        try? fm.createDirectory(atPath: dir + "/src", withIntermediateDirectories: true)
        for f in ["a.ts", "b.ts", "-x $(c).ts"] { try? "x".write(toFile: dir + "/src/" + f, atomically: true, encoding: .utf8) }
        try? "src/a.ts:42:7 - error\nsrc/no.ts:1:1\nsrc/a.ts:42:9\nsrc/b.ts(3,4): error\n\"src/-x $(c).ts\", line 5\n".write(toFile: dir + "/salida", atomically: true, encoding: .utf8)
        app.reload(settings("editor = \(fake) {file} {line} {column}")); app.perform("new_window"); pump(0.2); ready(1, "ventana para las rutas")
        run("cd ~/tienda"); ready(2, "rutas: en su carpeta"); run("clear"); ready(1, "rutas: limpio")
        run("cat salida; false"); ready(2, "un comando con errores")
        let v = view, id = done()[0].card; wait("la cabecera dice cuántos sitios señala") { header(id).contains("Error 1 · 3 ubicaciones") }
        func y(_ s: String) -> Int { let l = v.session.withTerminal { t in t.layout().rows.first { r in t.line(abs: r.line)?.cells.map(\.text).joined().contains(s) == true } }; return (l?.y ?? 0) + v.renderer.font.cellH / 2 }
        mouse(.mouseMoved, col: 3, y: y("a.ts:42:7"), mods: .command); wait("con ⌘ se reconoce y existe") { v.placeFile == dir + "/src/a.ts" }
        shot("17-ruta-subrayada")
        mouse(.leftMouseDown, col: 3, y: y("a.ts:42:7"), mods: .command); opens("⌘clic la abre en su línea", dir + "/src/a.ts\n42\n7\n")
        mouse(.mouseMoved, col: 3, y: y("no.ts"), mods: .command); pump(0.3); check("la que no existe no se subraya", v.pointed != nil && v.placeFile == nil)
        mouse(.mouseMoved, col: 3, y: y("a.ts:42:7")); check("sin ⌘, nada", v.pointed == nil && v.placeFile == nil)
        mouse(.leftMouseDown, col: 3, y: y("b.ts"), mods: .command); opens("sin pasar antes por encima también", dir + "/src/b.ts\n3\n4\n")
        mouse(.leftMouseDown, col: 6, y: y("$(c)"), mods: .command); opens("un nombre raro llega entero", dir + "/src/-x $(c).ts\n5\n1\n")
        let p = NSPoint(x: v.config.paddingX + 30, y: v.config.paddingY + CGFloat(y("a.ts:42:7")) / v.window!.backingScaleFactor)
        let e = NSEvent.mouseEvent(with: .rightMouseDown, location: v.convert(p, to: nil), modifierFlags: [], timestamp: 0, windowNumber: v.window!.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        let items = v.menu(for: e)?.items ?? []; check("menú del archivo", items.prefix(3).map(\.title) == ["Abrir en el editor", "Copiar ruta", "Mostrar en Finder"] && items.contains { $0.title == "Copiar comando" })
        if items.count > 1 { _ = items[1].target?.perform(items[1].action, with: items[1]); check("copiar ruta", copied() == dir + "/src/a.ts") }
        // Teclado
        key("e", 14, .command); wait("⌘E va al primer error") { v.error?.file == dir + "/src/a.ts" }; shot("18-error-elegido")
        key("e", 14, .command); key("e", 14, .command); wait("cada pulsación avanza uno, sin repetir línea") { v.error?.file.hasSuffix(").ts") == true }
        key("e", 14, .command); wait("y da la vuelta") { v.error?.file.hasSuffix("a.ts") == true }
        key("e", 14, [.command, .shift]); key("e", 14, [.command, .shift]); wait("⌘⇧E retrocede") { v.error?.file.hasSuffix("b.ts") == true }
        key("\r", 36); opens("Intro lo abre", dir + "/src/b.ts\n3\n4\n"); check("y no llega al shell", layout().frames.count == 2)
        key("\u{1b}", 53); check("Escape lo deja", v.error == nil)
        key("e", 14, .command); wait("otra vez") { v.error != nil }; type("echo hola"); check("escribir lo deja", v.error == nil); wait("y llega al shell") { v.session.withTerminal { $0.rowText($0.cursorY).contains("echo hola") } }
        key("\r", 36); ready(3, "y lo escrito se ejecuta")
        key("e", 14, .command); wait("y otra") { v.error != nil }; TerminalView.pasteboard.clearContents(); TerminalView.pasteboard.setString("#", forType: .string); v.pasteClipboard(); check("pegar también lo deja", v.error == nil); key("u", 32, .control)
        // Borrar o repintar no deja el resaltado sobre otra cosa
        run("clear"); wait("limpio") { !shows("no.ts") }; run("cat salida; sleep 1; printf '\\e[2J\\e[Hot''ra cosa\\n'; sleep 1; cat salida; false"); wait("sale la salida") { shows("no.ts:1:1") && !shows("otra cosa") }
        app.perform("previous_command"); key("e", 14, .command); wait("se elige en un comando en marcha") { v.error != nil }
        wait("al borrarse el texto se quita") { shows("otra cosa") && v.error == nil }; wait("acaba") { shows("no.ts:1:1") && layout().frames.last?.state == .writing }
        let down = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: v.window!.windowNumber, context: nil, characters: "e", charactersIgnoringModifiers: "e", isARepeat: false, keyCode: 14)!
        check("el menú no se queda con ⌘E", !NSApp.mainMenu!.performKeyEquivalent(with: down) && v.error == nil)
        // Los fallos se cuentan con el nombre del editor, y vim va en un panel
        script(home + "/nvim", "#!/bin/sh\necho \"abre $*\"; pwd; sleep 30\n")
        app.reload(settings("editor = \(home)/nvim")); key("e", 14, .command); wait("elige uno") { v.error != nil }; key("\r", 36)
        wait("un editor de terminal abre un panel") { ctl.panes.count == 2 && shows("abre +call cursor(42,7) ") && shows("tienda") }; pump(0.2); windowShot("19-editor-en-panel")
        app.perform("close_surface"); wait("se cierra") { ctl.panes.count == 1 }
        ctl.window?.close(); pump(0.2); app.reload(settings())
    }

    private func iconSteps() {
        let font = { (f: String) in FontSet.get(family: f, size: 14, scale: 2, adjust: 0, device: Renderer.device!) }
        // Sin depender de lo que haya instalado: Menlo está siempre y no trae iconos.
        let menlo = font("Menlo"), c = "\u{E0A0}"
        check("la rama la dibuja la app", !menlo.isMissing(0xE0A0) && BoxDrawing.handles(0xE0A0)); _ = menlo.glyph(0xE0A0, style: 0, wide: false) { c }
        check("un peso en el nombre se encuentra", FontSet.resolve("Helvetica Neue Light", 12).map { CTFontCopyPostScriptName($0) as String } == "HelveticaNeue-Light")
        check("un nombre completo instalado manda", FontSet.resolve("Arial Black", 12).map { CTFontCopyFamilyName($0) as String } == "Arial Black")
        check("una fuente que no está no se finge", FontSet.resolve("No Existe Light", 12) == nil && FontSet.resolve("", 12) == nil)
        let old = app.config; app.reload(Config.parse("font-family = No Existe")); check("y se avisa", app.problems.count == 1 && app.problems[0].contains("No Existe")); app.reload(old)
        if NSFontManager.shared.availableFontFamilies.contains(where: { $0.contains("Nerd Font") }) {
            check("los iconos salen de una Nerd Font instalada", [0xF126, 0xE709, 0xF013, 0xF0E7].allSatisfy { !menlo.isMissing($0) })
            run("clear; printf '\\ue0a0 main \\uf126 \\uf013 \\ue0b0 ana\\n'"); pump(0.4)
        } else { print("(sin Nerd Font instalada: no se prueban los iconos)") }
    }

    /// Milisegundos de CPU de este hilo por fotograma de 100 columnas: el mejor de varios grupos, para que no cuenten otros procesos.
    private func frameTime(_ text: String, rows: Int = 30, cards: Bool = false) -> Double {
        let t = Terminal(cols: 100, rows: rows), r = view.renderer!, frames = 50
        t.setMetrics(cell: r.font.cellH, header: r.font.cellH + 12, gap: 16); t.enableCards(key: "x"); t.setCardsVisible(cards); t.feed(text)
        if cards { let n = t.layout().frames.count; check("las tarjetas de la medida se ven (\(n))", n > 5) }
        return (0..<20).map { _ in
            let start = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)
            for _ in 0..<frames { r.build(t, FrameState()) }
            return Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - start) / Double(frames) / 1e6
        }.min()!
    }
}

extension Terminal {
    static func visible(_ t: Terminal, _ row: Int) -> String { t.line(abs: t.viewTopAbs + row)?.cells.map(\.text).joined() ?? "" }
}
