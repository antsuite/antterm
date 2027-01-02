import AppKit
import QuartzCore
import TerminalCore

protocol TerminalViewDelegate: AnyObject {
    func terminal(_ v: TerminalView, perform action: String)
    func terminalChanged(_ v: TerminalView)
    /// Un editor de terminal: se abre en un panel nuevo.
    func terminal(_ v: TerminalView, run command: [String], in directory: String?)
    func terminalFocused(_ v: TerminalView)
    func terminalExited(_ v: TerminalView)
    func terminalCleared(_ v: TerminalView)
}

/// Un panel: sesión + dibujo + entrada.
final class TerminalView: NSView {
    typealias CardButton = (card: UInt32, action: CardAction, enabled: Bool)

    weak var delegate: TerminalViewDelegate?
    let session: Session
    private(set) var config: Config
    private(set) var theme: Theme
    private var fontSize: Double
    private(set) var renderer: Renderer!
    private var metal: CAMetalLayer { layer as! CAMetalLayer }

    private(set) var cols: Int, rows: Int
    var oscTitle = ""
    private(set) var hasExited = false, failedToStart = false
    private let started = Date()

    private var framePending = false, lastFrame = 0.0
    private let dirtyLock = NSLock()
    private var dirtyQueued = false
    private var blinkTimer: Timer?, blinkOn = true
    private var lastBell = 0.0

    // Entrada
    var marked = "", inKeyDown = false, typed = ""
    var pressedButton: Int?, lastMouseCell = (-1, -1)
    var selectionAnchor: (GridPoint, NSPoint)?, selectionUnit = 1
    var autoscroll: Timer?, scrollLines: CGFloat = 0, scrollPixels: CGFloat = 0, scrollEnd: Timer?
    var hoverLink: UInt16 = 0

    // Tarjetas
    var selectedCard: UInt32?
    /// Posición del ratón en la vista; nil fuera de ella o mientras se escribe.
    var pointer: NSPoint?
    var hoverCard: UInt32?, hoverButton: CardAction?
    var pressedCardButton: CardButton?
    /// El último cursor puesto por un botón: la mano.
    var hasHandCursor = false
    /// Solo mientras hay un comando en marcha: su tiempo cambia aunque no escriba nada.
    private var cardTick: Timer?
    /// La tecla que se quedó la vista: el programa tampoco debe saber que se soltó.
    var keptKey: UInt16?

    // Búsqueda
    let searchUI = TerminalSearch()

    /// Para los avisos: ni otro panel ni otra ejecución lo repiten.
    let id = UUID().uuidString
    static var pasteboard = NSPasteboard.general

    /// Trae contenido de una sesión anterior.
    let restored: Bool
    private var cleared = false
    /// Algo que guardar además de lo que ya traía.
    var hasNews: Bool { cleared || session.used }
    /// La última carpeta conocida: al terminar el shell ya no se le puede preguntar.
    private var lastDirectory: String?
    var directory: String? {
        if let d = session.workingDirectory { lastDirectory = d }
        return lastDirectory
    }
    var saved: SavedPane { SavedPane(directory: directory, command: session.withTerminal { $0.lastCommand }) }
    /// El que puso el programa o, si no, el programa y la carpeta.
    var title: String {
        if !oscTitle.isEmpty { return oscTitle }
        let t = [session.foregroundName, directory.map { ($0 as NSString).abbreviatingWithTildeInPath }].compactMap { $0 }.joined(separator: " — ")
        return t.isEmpty ? "antTerm" : t
    }

    init(config: Config, directory: String?, fontSize: Double? = nil, restore: (text: String, note: String)? = nil, command: [String]? = nil) throws {
        restored = restore != nil; lastDirectory = directory
        self.config = config
        self.fontSize = fontSize ?? config.fontSize
        theme = config.theme(dark: NSApp.isDark)
        cols = config.windowCols; rows = config.windowRows
        var o = Session.Options()
        o.cols = cols; o.rows = rows; o.scrollback = config.scrollbackLines
        o.directory = directory ?? config.workingDirectory
        o.cards = config.commandCards; o.restore = restore
        if let command { o.command = command } else if let c = config.command { o.command = ["/bin/sh", "-c", "exec " + c] }
        let theme = self.theme
        session = try Session(o) { t in
            t.baseColors = theme.colors
            t.defaultCursorShape = config.cursorStyle; t.defaultCursorBlink = config.cursorBlink
            t.setCardsVisible(config.commandCards)
        }
        super.init(frame: .zero)
        wantsLayer = true
        layerContentsRedrawPolicy = .duringViewResize
        updateFont(scale: NSScreen.main?.backingScaleFactor ?? 2)
        registerForDraggedTypes([.fileURL, .string])
        session.onOutput = { [weak self] in self?.outputArrived() }
        session.onEvent = { [weak self] e in DispatchQueue.main.async { self?.handle(e) } }
        session.onExit = { [weak self] code in DispatchQueue.main.async { self?.exited(code) } }
        session.start()
    }
    required init?(coder: NSCoder) { fatalError() }

    /// Deja de usar la vista: cierra el proceso.
    func shutdown() {
        searchUI.cancelRefresh()
        AppDelegate.shared.notifier.forget(self)
        blinkTimer?.invalidate(); autoscroll?.invalidate(); scrollEnd?.invalidate(); cardTick?.invalidate()
        session.onOutput = nil; session.onEvent = nil; session.onExit = nil
        if !hasExited { session.terminate() }
    }

    override func makeBackingLayer() -> CALayer {
        let l = CAMetalLayer()
        l.device = Renderer.device; l.pixelFormat = .bgra8Unorm; l.framebufferOnly = true
        l.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
        l.isOpaque = config.backgroundOpacity >= 1
        l.contentsGravity = .topLeft
        return l
    }
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { false }
    override var mouseDownCanMoveWindow: Bool { false }

    // MARK: Geometría

    var scale: CGFloat { window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2 }
    var padPx: (x: Int, y: Int) { (Int((config.paddingX * scale).rounded()), Int((config.paddingY * scale).rounded())) }

    private func updateFont(scale: CGFloat) {
        guard let device = Renderer.device else { return }
        let f = FontSet.get(family: config.fontFamily, size: fontSize, scale: scale, adjust: config.cellHeightAdjust, device: device)
        if renderer == nil { renderer = Renderer(font: f) } else { renderer.font = f }
        let pt = { (v: CGFloat) in Int((v * scale).rounded()) }
        session.withTerminal { $0.setMetrics(cell: f.cellH, header: f.cellH + pt(CardLook.header), gap: pt(CardLook.gap)) }
    }
    func contentSize(cols: Int, rows: Int) -> NSSize {
        NSSize(width: CGFloat(cols * renderer.font.cellW) / scale + 2 * config.paddingX,
               height: CGFloat(rows * renderer.font.cellH) / scale + 2 * config.paddingY)
    }
    override func setFrameSize(_ s: NSSize) { super.setFrameSize(s); relayout() }
    override func viewDidChangeBackingProperties() { super.viewDidChangeBackingProperties(); updateFont(scale: scale); relayout() }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil else { return }
        updateFont(scale: scale); relayout(); restartBlink()
    }

    private func relayout() {
        guard window != nil, bounds.width > 1, bounds.height > 1 else { return }
        let px = CGSize(width: (bounds.width * scale).rounded(), height: (bounds.height * scale).rounded())
        metal.contentsScale = scale; metal.drawableSize = px
        let f = renderer.font
        let c = max(2, (Int(px.width) - 2 * padPx.x) / f.cellW), r = max(1, (Int(px.height) - 2 * padPx.y) / f.cellH)
        if c != cols || r != rows {
            cols = c; rows = r
            searchUI.resized(self); error = nil; setPlace(nil)
            session.resize(cols: c, rows: r, cellPixels: (f.cellW, f.cellH))
        } else { session.withTerminal { $0.cellPixelSize = (f.cellW, f.cellH) } }
        renderNow(synchronous: true)
    }

    func apply(_ c: Config) {
        let sizeChanged = c.fontSize != config.fontSize
        config = c
        if sizeChanged { fontSize = c.fontSize }
        theme = c.theme(dark: NSApp.isDark)
        let theme = self.theme
        session.withTerminal { t in
            t.baseColors = theme.colors
            t.defaultCursorShape = c.cursorStyle; t.defaultCursorBlink = c.cursorBlink
            t.setCardsVisible(c.commandCards)
        }
        searchUI.refreshSoon(self)
        metal.isOpaque = c.backgroundOpacity >= 1
        updateFont(scale: scale); relayout(); restartBlink()
        delegate?.terminalChanged(self)
    }
    /// Cambio claro/oscuro del sistema.
    func appearanceChanged() {
        apply(config)
        if session.withTerminal({ $0.modes.colorSchemeReports }) {
            session.write(session.withTerminal { t in t.reportColorScheme(); return t.takeResponses() })
        }
    }
    var backgroundColor: UInt32 { session.withTerminal { $0.colors.background } }
    var currentFontSize: Double { fontSize }

    // MARK: Dibujo

    private func outputArrived() {
        dirtyLock.lock(); let queued = dirtyQueued; dirtyQueued = true; dirtyLock.unlock()
        if queued { return }
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            dirtyLock.lock(); dirtyQueued = false; dirtyLock.unlock()
            searchUI.refreshSoon(self)
            // En una pestaña oculta no se dibuja, pero su título sigue al día.
            if isHiddenOrHasHiddenAncestor { noteChange() } else { scheduleFrame() }
        }
    }
    func scheduleFrame() {
        if framePending || window == nil || isHiddenOrHasHiddenAncestor { return }
        framePending = true
        let fps = Double(window?.screen?.maximumFramesPerSecond ?? 60)
        // Una ventana tapada se actualiza despacio: basta para miniaturas y ahorra energía.
        let interval = window!.occlusionState.contains(.visible) ? 1 / fps : 0.25
        let delay = max(0, lastFrame + interval - CACurrentMediaTime())
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self else { return }
            framePending = false; renderNow()
        }
    }
    private func renderNow(synchronous: Bool = false) {
        guard window != nil, renderer != nil else { return }
        lastFrame = CACurrentMediaTime()
        // Salida sincronizada (modo 2026): espera, como máximo un segundo.
        var tick: TimeInterval?
        let hold = session.withTerminal { t -> Bool in
            if !synchronous, t.modes.syncOutput, let s = t.syncStarted, Date().timeIntervalSince(s) < 1 { return true }
            updateCards(t)
            renderer.build(t, frameState)
            tick = t.nextTick
            return false
        }
        if hold { DispatchQueue.main.asyncAfter(deadline: .now() + 0.02) { [weak self] in self?.scheduleFrame() }; return }
        updateCursor()
        metal.presentsWithTransaction = synchronous
        renderer.draw(to: metal, synchronous: synchronous)
        cardTick?.invalidate(); cardTick = nil
        if let tick {
            let t = Timer(timeInterval: tick + 0.005, repeats: false) { [weak self] _ in self?.scheduleFrame() }
            RunLoop.main.add(t, forMode: .common); cardTick = t
        }
        noteChange()
    }
    private var frameState: FrameState {
        var f = FrameState()
        f.focused = isFocused; f.cursorOn = blinkOn; f.preedit = marked; f.theme = theme
        f.boldIsBright = config.boldIsBright; f.opacity = config.backgroundOpacity
        f.dim = hasSiblings && window?.firstResponder !== self && searchUI.bar == nil ? 1 - config.unfocusedSplitOpacity : 0
        (f.padX, f.padY) = padPx; f.scale = scale
        f.selectedCard = selectedCard; f.hoverCard = hoverCard; f.hoverButton = hoverButton
        f.hoverLink = hoverLink
        f.searchMatch = searchUI.current ?? error?.place.span
        if placeFile != nil { f.hoverPlace = pointed?.span }
        return f
    }
    private var hasSiblings: Bool { (superview?.subviews.lazy.filter { $0 is TerminalView && !$0.isHidden }.count ?? 1) > 1 }
    func snapshot() -> CGImage? {
        session.withTerminal { updateCards($0); renderer.build($0, frameState) }
        return renderer.snapshot(width: Int(metal.drawableSize.width), height: Int(metal.drawableSize.height))
    }

    private var changePending = false
    /// Avisa (con freno) de que el título o el directorio pueden haber cambiado.
    private func noteChange() {
        if changePending { return }
        changePending = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
            guard let self else { return }
            changePending = false; delegate?.terminalChanged(self)
        }
    }

    var isTicking: Bool { cardTick != nil }
    override func viewDidUnhide() { super.viewDidUnhide(); scheduleFrame() } // oculta no se dibuja, ni sigue el tiempo

    // MARK: Foco y parpadeo

    private var isFocused: Bool { window?.isKeyWindow == true && window?.firstResponder === self }
    override func becomeFirstResponder() -> Bool {
        DispatchQueue.main.async { [self] in focusChanged(); delegate?.terminalFocused(self) }
        return true
    }
    override func resignFirstResponder() -> Bool { DispatchQueue.main.async { [self] in focusChanged() }; return true }
    private var reportedFocus = false
    func focusChanged() {
        let f = isFocused
        restartBlink(); scheduleFrame()
        if f == reportedFocus { return }
        reportedFocus = f
        if session.withTerminal({ $0.modes.focusEvents }) { session.write(f ? "\u{1b}[I" : "\u{1b}[O") }
    }
    func restartBlink() {
        blinkOn = true
        blinkTimer?.invalidate(); blinkTimer = nil
        guard isFocused else { return }
        let t = Timer(timeInterval: 0.6, repeats: true) { [weak self] _ in
            guard let self else { return }
            let blinks = session.withTerminal { $0.cursorBlink && $0.modes.cursorVisible }
            if !blinks { if !blinkOn { blinkOn = true; scheduleFrame() }; return }
            blinkOn.toggle(); scheduleFrame()
        }
        RunLoop.main.add(t, forMode: .common); blinkTimer = t
    }

    // MARK: Eventos del terminal

    private func handle(_ e: TerminalEvent) {
        switch e {
        case .title(let t): oscTitle = t; delegate?.terminalChanged(self)
        case .bell:
            let now = CACurrentMediaTime()
            if now - lastBell > 0.2 { lastBell = now; NSSound.beep(); if !NSApp.isActive { NSApp.requestUserAttention(.informationalRequest) } }
        case .clipboard(let s): copy(s)
        case .colorsChanged: delegate?.terminalChanged(self); scheduleFrame()
        case .finished, .notify: AppDelegate.shared.notifier.handle(e, from: self)
        case .workingDirectory: break // se consulta al sistema, sin depender del shell
        }
    }
    private func exited(_ code: Int32) {
        hasExited = true
        // Un fallo inmediato (p. ej. un comando inexistente) se deja a la vista.
        if code != 0 && Date().timeIntervalSince(started) < 1.5 {
            failedToStart = true
            session.withTerminal { $0.feed("\r\n\u{1b}[0;33m\(tr("terminal.exited", ["code": code]))\u{1b}[0m") }
            scheduleFrame()
        } else { delegate?.terminalExited(self) }
    }

    // MARK: Archivos

    /// Lo que parece una ruta bajo el puntero, con ⌘; si ya se sabe si existe, y el archivo.
    var pointed: FilePlace?, placeFile: String?
    var placeKnown = false
    /// Una consulta al disco a la vez: si no responde, solo espera la última.
    var looking = false, menuLooking = false, nextLook: (() -> Void)?
    /// El error que se recorre con el teclado.
    var error: (card: UInt32, place: FilePlace, file: String, text: String)? { didSet { if error == nil { errorTurn += 1 } } }
    /// Cambia al dejar de recorrerlos: una respuesta tardía del disco ya no vale.
    var errorTurn = 0
    /// Los editores que abren las pruebas y los de verdad pasan por aquí.
    static let files = DispatchQueue(label: "files", qos: .userInitiated, attributes: .concurrent)
    lazy var errorQueue = DispatchQueue(label: "errors", qos: .userInitiated)

    // MARK: Acciones

    func perform(_ name: String, _ arg: String) -> Bool {
        switch name {
        case "copy_to_clipboard": copySelection()
        case "paste_from_clipboard": pasteClipboard()
        case "select_all": session.withTerminal { $0.selectAll() }
        case "increase_font_size": setFontSize(fontSize + (Double(arg) ?? 1))
        case "decrease_font_size": setFontSize(fontSize - (Double(arg) ?? 1))
        case "reset_font_size": setFontSize(config.fontSize)
        case "clear_screen": session.withTerminal { $0.clearAll() }; cleared = true; searchUI.refreshSoon(self); delegate?.terminalCleared(self)
        case "reset": session.withTerminal { $0.fullReset() }; cleared = true; searchUI.refreshSoon(self); delegate?.terminalCleared(self)
        case "scroll_to_top": session.withTerminal { $0.scrollView(by: .max / 2) }
        case "scroll_to_bottom": session.withTerminal { $0.scrollToBottom() }
        case "scroll_page_up": session.withTerminal { $0.scrollView(by: max(1, rows - 1)) }
        case "scroll_page_down": session.withTerminal { $0.scrollView(by: -max(1, rows - 1)) }
        case "text": sendText(Config.unescape(arg))
        case "previous_command": selectCard(by: -1)
        case "next_command": selectCard(by: 1)
        case "next_error": stepError(1)
        case "previous_error": stepError(-1)
        case "start_search": startSearch()
        case "navigate_search": navigate(arg == "previous" ? 1 : -1)
        default: return false
        }
        scheduleFrame()
        return true
    }
    func setFontSize(_ s: Double) {
        fontSize = min(max(s, 4), 200)
        updateFont(scale: scale); relayout()
    }

    // MARK: Accesibilidad

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .textArea }
    override func accessibilityLabel() -> String? { tr("terminal.label") }
    override func accessibilityValue() -> Any? { session.withTerminal { $0.accessibleText } }
    override func accessibilitySelectedText() -> String? { session.withTerminal { $0.selectedText } }
}

extension NSApplication {
    var isDark: Bool { effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua }
}
