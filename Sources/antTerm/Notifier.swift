import AppKit
import TerminalCore
import UserNotifications

/// Avisa de lo que pasa en las pestañas que no se están mirando: aviso del sistema y marca en la pestaña.
/// Uno por panel; el nuevo sustituye al anterior.
final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    private final class Pane {
        let pace = Pace()
        /// Lo último que pidió un programa antes de que tocara enseñarlo.
        var pending: Timer?
        var shown = false
    }
    private var panes: [String: Pane] = [:]

    /// Las pruebas las sustituyen: nunca piden permiso ni envían nada.
    lazy var deliver: (Notice, String) -> Void = { [weak self] in self?.send($0, $1) }
    lazy var withdraw: (String) -> Void = { [weak self] in self?.remove($0) }
    var isFront: (NSWindow) -> Bool = { NSApp.isActive && $0.isKeyWindow }

    private func isWatched(_ t: TerminalTab) -> Bool { t.owner?.current === t && t.window.map(isFront) == true }
    private func find(_ pane: String) -> (TerminalTab, TerminalView)? {
        for t in AppDelegate.shared.tabs { if let v = t.panes.first(where: { $0.id == pane }) { return (t, v) } }
        return nil
    }

    func handle(_ e: TerminalEvent, from v: TerminalView) {
        guard let (t, _) = find(v.id), !isWatched(t) else { return }
        switch e {
        case .finished(let end):
            guard let n = Notice.finished(end, tab: t.name, config: v.config) else { return }
            panes[v.id]?.pending?.invalidate()
            show(n, v.id)
        case .notify(let title, let body):
            guard let n = Notice.asked(title: title, body: body, tab: t.title, config: v.config) else { return }
            let p = pane(v.id), left = p.pace.hold()
            p.pending?.invalidate(); p.pending = nil
            guard left > 0 else { show(n, v.id); return }
            let timer = Timer(timeInterval: left, repeats: false) { [weak self, weak p] _ in
                p?.pending = nil; _ = p?.pace.hold()
                self?.show(n, v.id)
            }
            RunLoop.main.add(timer, forMode: .common); p.pending = timer
        default: break
        }
    }
    private func pane(_ id: String) -> Pane {
        if let p = panes[id] { return p }
        let p = Pane(); panes[id] = p; return p
    }
    private func show(_ n: Notice, _ id: String) {
        guard let (t, _) = find(id), !isWatched(t) else { return }
        if t.mark != .failed { t.mark = n.mark } // un fallo sin ver no lo tapa lo que venga después
        pane(id).shown = true
        deliver(n, id)
    }
    /// Se está mirando: ya no hace falta avisar.
    func seen(_ t: TerminalTab) {
        guard isWatched(t) else { return }
        if t.mark != nil { t.mark = nil }
        t.panes.forEach { clear($0.id) }
    }
    private func clear(_ id: String) {
        guard let p = panes[id] else { return }
        p.pending?.invalidate(); p.pending = nil
        if p.shown { p.shown = false; withdraw(id) }
    }
    /// Cambió la configuración: lo desactivado deja de esperar y, sin ningún aviso, tampoco hay marcas.
    func apply(_ c: Config) {
        if !c.programNotifications { panes.values.forEach { $0.pending?.invalidate(); $0.pending = nil } }
        guard !c.programNotifications, !c.commandNotifications else { return }
        for t in AppDelegate.shared.tabs { if t.mark != nil { t.mark = nil }; t.panes.forEach { clear($0.id) } }
    }
    /// El panel se cierra.
    func forget(_ v: TerminalView) { clear(v.id); panes[v.id] = nil }
    /// Al pulsar el aviso. Si el panel ya no existe, solo trae la app.
    func open(_ pane: String) {
        NSApp.activate()
        guard let (t, v) = find(pane), let c = t.owner else { return }
        if c.window?.isMiniaturized == true { c.window?.deminiaturize(nil) }
        c.window?.makeKeyAndOrderFront(nil)
        c.select(t)
        if t.container.zoomed != nil, t.container.zoomed != ObjectIdentifier(v) { t.container.zoomed = nil }
        t.focus(v)
        seen(t)
    }

    // MARK: Sistema

    /// nil fuera de un paquete .app: macOS no lo admite.
    private var center: UNUserNotificationCenter?
    func start() {
        guard Bundle.main.bundleIdentifier != nil, Bundle.main.bundleURL.pathExtension == "app" else { return }
        center = .current(); center?.delegate = self
    }
    /// macOS pregunta solo la primera vez. Si se niega, queda la marca de la pestaña.
    private func send(_ n: Notice, _ id: String) {
        guard let center else { return }
        let c = UNMutableNotificationContent()
        c.title = n.title; c.body = n.body
        center.requestAuthorization(options: .alert) { [weak self] ok, _ in
            DispatchQueue.main.async {
                // Pudo mirarse la pestaña mientras se contestaba.
                guard ok, self?.panes[id]?.shown == true else { return }
                center.add(UNNotificationRequest(identifier: id, content: c, trigger: nil)) { _ in
                    DispatchQueue.main.async { if self?.panes[id]?.shown != true { self?.remove(id) } }
                }
            }
        }
    }
    private func remove(_ id: String) {
        center?.removePendingNotificationRequests(withIdentifiers: [id])
        center?.removeDeliveredNotifications(withIdentifiers: [id])
    }
    /// Al salir: los avisos se retiran en segundo plano, y sin esperar el proceso acabaría antes.
    func finish() {
        guard let center, !panes.isEmpty else { return }
        AppDelegate.shared.tabs.flatMap(\.panes).forEach(forget)
        let done = DispatchSemaphore(value: 0)
        center.getDeliveredNotifications { _ in done.signal() }
        _ = done.wait(timeout: .now() + 0.5)
    }
    nonisolated func userNotificationCenter(_ c: UNUserNotificationCenter, willPresent n: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done([.banner, .list]) // con antTerm delante, pero en otra pestaña
    }
    nonisolated func userNotificationCenter(_ c: UNUserNotificationCenter, didReceive r: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        let id = r.notification.request.identifier
        DispatchQueue.main.async { AppDelegate.shared.notifier.open(id); done() }
    }
}
