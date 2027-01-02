import AntBridge
import Foundation

/// Divisiones de una pestaña guardada; cada hoja es la posición de su panel.
public indirect enum SavedPanes: Equatable, Sendable {
    case one(Int)
    case split(axis: SplitAxis, ratio: Double, a: SavedPanes, b: SavedPanes)

    /// Preorden, como en rust/ffi/src/history.rs.
    fileprivate func write(_ w: inout Writer) {
        switch self {
        case .one(let i): w.bool(false); w.int(i)
        case .split(let axis, let ratio, let a, let b): w.bool(true); w.bool(axis == .horizontal); w.real(ratio); a.write(&w); b.write(&w)
        }
    }
    fileprivate init(_ r: inout Reader) {
        guard r.bool() else { self = .one(r.int()); return }
        self = .split(axis: r.bool() ? .horizontal : .vertical, ratio: r.real(), a: SavedPanes(&r), b: SavedPanes(&r))
    }
}
public struct SavedPane: Equatable, Sendable {
    public var directory: String?, command: String?
    public init(directory: String?, command: String?) { self.directory = directory; self.command = command }
}
/// Una pestaña del histórico. Los tiempos son segundos Unix.
public struct HistoryEntry: Equatable, Identifiable, Sendable {
    public var id: String, title: String, name: String?, color: TabColor?, pinned: Bool
    /// El grupo que le puso el usuario; no confundir con `group`.
    public var tabGroup: String?
    public var layout: SavedPanes, panes: [SavedPane]
    /// `closed` nil: sigue abierta. `group`: común a lo que se cerró a la vez. `order`: lugar en su ventana.
    public var updated: Int, closed: Int?, group: String, order: Int
    /// Se cerró al salir de la app, o la app no llegó a cerrarla.
    public var byApp: Bool

    public init(id: String, title: String, name: String?, color: TabColor?, pinned: Bool, tabGroup: String? = nil, layout: SavedPanes, panes: [SavedPane],
                updated: Int, closed: Int?, group: String, order: Int, byApp: Bool) {
        self.id = id; self.title = title; self.name = name; self.color = color; self.pinned = pinned; self.tabGroup = tabGroup; self.layout = layout; self.panes = panes
        self.updated = updated; self.closed = closed; self.group = group; self.order = order; self.byApp = byApp
    }
    fileprivate init(_ r: inout Reader) {
        id = r.str(); title = r.str(); name = r.text(); color = r.text().flatMap { TabColor($0) }; pinned = r.bool(); tabGroup = r.text()
        layout = SavedPanes(&r); panes = r.list { SavedPane(directory: $0.text(), command: $0.text()) }
        updated = r.int(); closed = r.opt { $0.int() }; group = r.str(); order = r.int(); byApp = r.bool()
    }
    fileprivate func write(_ w: inout Writer) {
        w.str(id); w.str(title); w.opt(name); w.opt(color?.id); w.bool(pinned); w.opt(tabGroup)
        layout.write(&w); w.list(panes) { $0.opt($1.directory); $0.opt($1.command) }
        w.int(updated); w.bool(closed != nil); if let closed { w.int(closed) }
        w.str(group); w.int(order); w.bool(byApp)
    }
}

/// Las pestañas guardadas en disco. Se puede usar desde cualquier hilo.
public final class HistoryStore: @unchecked Sendable {
    public struct Failure: Error, CustomStringConvertible { public let description: String }
    private let ptr: OpaquePointer

    /// Hay algo guardado en la carpeta de siempre.
    public static var exists: Bool { ant_history_exists() }
    /// Sin carpeta, la de siempre.
    public init(directory: String = "") throws {
        var error = AntBuf()
        guard let p = directory.lend({ ant_history_open($0, $1, &error) }) else { throw Failure(description: string(error) ?? "") }
        ptr = p
    }
    deinit { ant_history_free(ptr) }

    public func newID() -> String { string(ant_history_new_id(ptr))! }
    /// Un texto nil es un panel sin cambios. Devuelve el error, si lo hay.
    public func save(_ e: HistoryEntry, _ texts: [String?]) -> String? {
        var w = Writer()
        e.write(&w); w.list(texts) { $0.opt($1) }
        return string(w.data.withUnsafeBufferPointer { ant_history_save(ptr, $0.baseAddress, $0.count) })
    }
    private func list(_ which: UInt8) -> [HistoryEntry] { var r = Reader(ant_history_list(ptr, which)); return r.list { HistoryEntry(&$0) } }
    /// De la más reciente a la más antigua.
    public func closed() -> [HistoryEntry] { list(0) }
    /// Lo último que se cerró a la vez.
    public func lastGroup() -> [HistoryEntry] { list(1) }
    /// Las que quedaron abiertas al acabar la ejecución anterior, sin las fijadas.
    public func lastSession() -> [HistoryEntry] { list(2) }
    public func get(_ id: String) -> HistoryEntry? { var r = Reader(id.lend { ant_history_get(ptr, $0, $1) }); return r.opt { HistoryEntry(&$0) } }
    /// La entrada, si se puede volver a abrir: ni está abierta aquí ni en otra copia de la app.
    public func reopenable(_ id: String) -> HistoryEntry? { var r = Reader(id.lend { ant_history_reopenable(ptr, $0, $1) }); return r.opt { HistoryEntry(&$0) } }
    /// Deja constancia de que esta ejecución sigue viva.
    public func touch() { ant_history_touch(ptr) }
    public func text(_ id: String, _ pane: Int) -> String? { string(id.lend { ant_history_text(ptr, $0, $1, max(0, pane)) }) }
    /// La línea donde aparece.
    public func find(_ id: String, _ query: String) -> String? { string(id.lend { p, n in query.lend { ant_history_find(ptr, p, n, $0, $1) } }) }
    public func delete(_ id: String) -> String? { string(id.lend { ant_history_delete(ptr, $0, $1) }) }
    /// Todas las cerradas.
    public func clear() -> String? { string(ant_history_clear(ptr)) }
    public func prune(days: Int, megabytes: Int) { ant_history_prune(ptr, days, megabytes) }
    /// Segundos entre guardados de un panel de ese tamaño.
    public static func wait(bytes: Int) -> Double { ant_history_wait(bytes) }
}

/// Un trozo con el mismo aspecto, para la vista previa.
public struct HistoryRun: Equatable, Sendable {
    public let text: String, fg: UInt32, bg: UInt32?, flags: UInt16
    public static func runs(_ saved: String, colors: ColorScheme, lastLines: Int) -> [HistoryRun] {
        var c = colors.c
        var r = Reader(saved.lend { ant_history_runs($0, $1, &c, max(1, lastLines)) })
        return r.list { HistoryRun(text: $0.str(), fg: UInt32($0.int()), bg: $0.opt { UInt32($0.int()) }, flags: UInt16($0.int())) }
    }
}

/// Fechas en español.
public enum HistoryDate {
    public static var now: Int { Int(Date().timeIntervalSince1970) }
    public static func day(_ t: Int) -> String { string(ant_history_label(0, Int64(t)))! }
    public static func time(_ t: Int) -> String { string(ant_history_label(1, Int64(t)))! }
    /// La línea que separa lo anterior de lo nuevo.
    public static func note(_ t: Int) -> String { string(ant_history_label(2, Int64(t)))! }
}

public enum Workspace {
    public typealias Tab = (active: Int, entry: HistoryEntry)
    public typealias Window = (selected: Int, tabs: [Tab])

    public static func save(_ windows: [Window], to path: String) throws {
        var w = Writer()
        w.str(path)
        w.list(windows) { w, window in
            w.int(window.selected)
            w.list(window.tabs) { w, tab in w.int(tab.active); tab.entry.write(&w) }
        }
        if let error = string(w.data.withUnsafeBufferPointer({ ant_workspace_save($0.baseAddress, $0.count) })) {
            throw HistoryStore.Failure(description: error)
        }
    }

    public static func load(_ path: String) throws -> [Window] {
        var r = Reader(path.lend { ant_workspace_load($0, $1) })
        let error = r.str()
        guard error.isEmpty else { throw HistoryStore.Failure(description: error) }
        return r.list { r in (r.int(), r.list { r in (r.int(), HistoryEntry(&r)) }) }
    }
}
