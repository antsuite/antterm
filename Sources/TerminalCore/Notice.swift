import AntBridge
import Foundation

/// Un comando que acabó. Los avisos son cosa del motor: rust/core/src/notify.rs.
public struct CommandEnd: Equatable {
    public let command: String?, directory: String, status: Int?, seconds: Int
    init(_ r: inout Reader) {
        command = r.text(); directory = r.str(); status = r.opt { $0.int() }; seconds = r.int()
    }
}
public struct Notice: Equatable {
    /// Lo que queda en la pestaña hasta que se mira; en el orden de Rust.
    public enum Mark: Int {
        case done, failed, asked
        public var symbol: String { ["✓", "✗", "●"][rawValue] }
        /// Para el lector de pantalla.
        public var label: String { [tr("notify.label_done"), tr("notify.label_failed"), tr("notify.label_asked")][rawValue] }
    }
    public let title: String, body: String, mark: Mark

    private init?(_ b: AntBuf) {
        var r = Reader(b)
        guard r.bool() else { return nil }
        title = r.str(); body = r.str(); mark = Mark(rawValue: r.int())!
    }
    /// nil si duró poco, lo cortó el usuario o están desactivados. `tab`: el nombre que le puso el usuario.
    public static func finished(_ e: CommandEnd, tab: String?, config: Config) -> Notice? {
        var w = Writer()
        w.opt(e.command); w.str(e.directory); w.bool(e.status != nil); if let s = e.status { w.int(s) }
        w.int(e.seconds); w.opt(tab)
        w.bool(config.commandNotifications); if config.commandNotifications { w.int(config.commandNotificationsAfter) }
        return w.data.withUnsafeBufferPointer { Notice(ant_notice_finished($0.baseAddress, $0.count)) }
    }
    /// nil si están desactivados. `tab`: su título, para los que no traen uno.
    public static func asked(title: String?, body: String, tab: String, config: Config) -> Notice? {
        guard config.programNotifications else { return nil }
        var w = Writer()
        w.opt(title); w.str(body); w.str(tab)
        return w.data.withUnsafeBufferPointer { Notice(ant_notice_asked($0.baseAddress, $0.count)) }
    }
}
/// Reparte los avisos de un programa.
public final class Pace {
    private let ptr = ant_pace_new()
    public init() {}
    deinit { ant_pace_free(ptr) }
    /// Segundos que faltan para poder avisar; cero, ya, y cuenta como hecho.
    public func hold() -> TimeInterval { ant_pace_hold(ptr) }
}
