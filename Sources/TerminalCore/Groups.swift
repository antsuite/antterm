import AntBridge

/// Repositorio (desde un worktree, el principal) y rama de una carpeta.
public struct Place: Equatable, Sendable {
    public let root: String, branch: String?
    public init(root: String, branch: String?) { self.root = root; self.branch = branch }
    /// Toca el disco.
    public init?(directory: String) {
        var r = Reader(directory.lend { ant_place($0, $1) })
        guard r.bool() else { return nil }
        root = r.str(); branch = r.text()
    }
}
/// Orden y nombres de los grupos de pestañas: rust/core/src/groups.rs. Los órdenes son índices de las que hay.
public enum Groups {
    public struct Slot: Equatable {
        public var pinned: Bool, group: String?
        public init(pinned: Bool, group: String?) { self.pinned = pinned; self.group = group }
    }
    private static func call(_ s: [Slot], _ f: (UnsafePointer<UInt8>?, Int) -> AntBuf, _ rest: (inout Writer) -> Void = { _ in }) -> [Int] {
        var w = Writer()
        w.list(s) { $0.bool($1.pinned); $0.opt($1.group) }; rest(&w)
        var r = Reader(w.data.withUnsafeBufferPointer { f($0.baseAddress, $0.count) })
        return r.list { $0.int() }
    }
    public static func arrange(_ s: [Slot]) -> [Int] { call(s, ant_groups_arrange) }
    /// Lleva `from` a `to`, contado sin ella, y a ese grupo.
    public static func drop(_ s: [Slot], from: Int, to: Int, group: String?) -> [Int] { call(s, ant_groups_drop) { $0.int(from); $0.int(to); $0.opt(group) } }
    /// Lleva un grupo entero a su sitio entre los demás.
    public static func move(_ s: [Slot], group: String, to: Int) -> [Int] { call(s, ant_groups_move) { $0.str(group); $0.int(to) } }
    /// Una fila visible de la barra, a lo largo de ella. Sin `tab`, la cabecera de un grupo.
    public struct Row {
        public var start: Double, end: Double, tab: Int?, group: String?
        public init(start: Double, end: Double, tab: Int?, group: String?) { self.start = start; self.end = end; self.tab = tab; self.group = group }
    }
    /// Dónde cae una pestaña arrastrada. `line`: dónde se dibuja la marca.
    public enum Target: Equatable { case between(to: Int, group: String?, line: Double), onto(Int), into(String) }
    private static func put(_ rows: [Row], _ w: inout Writer) { w.list(rows) { $0.real($1.start); $0.real($1.end); $0.int($1.tab ?? -1); $0.opt($1.group) } }
    /// Lo que pasaría al soltar en `at`. nil: nada. `fixed`: los grupos los decide el repositorio.
    public static func target(_ s: [Slot], _ rows: [Row], from: Int, at: Double, fixed: Bool) -> Target? {
        var w = Writer()
        w.list(s) { $0.bool($1.pinned); $0.opt($1.group) }; put(rows, &w); w.int(from); w.real(at); w.bool(fixed)
        var r = Reader(w.data.withUnsafeBufferPointer { ant_groups_target($0.baseAddress, $0.count) })
        switch r.int() {
        case 1: return .between(to: r.int(), group: r.text(), line: r.real())
        case 2: return .onto(r.int())
        case 3: return .into(r.str())
        default: return nil
        }
    }
    /// Lo mismo con un grupo entero: su sitio entre los demás.
    public static func target(_ rows: [Row], group: String, at: Double) -> (to: Int, line: Double)? {
        var w = Writer(); put(rows, &w); w.str(group); w.real(at)
        var r = Reader(w.data.withUnsafeBufferPointer { ant_groups_group_target($0.baseAddress, $0.count) })
        return r.opt { ($0.int(), $0.real()) }
    }
    /// El nombre de cada repositorio.
    public static func labels(_ roots: [String]) -> [String] {
        var w = Writer(); w.strings(roots)
        var r = Reader(w.data.withUnsafeBufferPointer { ant_groups_labels($0.baseAddress, $0.count) })
        return r.list { $0.str() }
    }
    /// Lo más importante de lo que esconde un grupo plegado.
    public static func worst(_ m: [Notice.Mark]) -> Notice.Mark? {
        let b = m.map { UInt8($0.rawValue) }
        return Notice.Mark(rawValue: Int(ant_groups_worst(b, b.count)))
    }
}
/// «Fira Code Light»: familia y peso, de 100 a 900.
public func fontWeight(_ name: String) -> (family: String, weight: Int)? {
    var r = Reader(name.lend { ant_font_weight($0, $1) })
    return r.opt { ($0.str(), $0.int()) }
}
/// Colores de una pestaña en la barra; `background`, el del terminal.
public struct TabLook: Equatable {
    public let fill: UInt32, text: UInt32, detail: UInt32
    public init(background: UInt32, color: UInt32?, selected: Bool) {
        let l = ant_tab_look(background, color.map(Int64.init) ?? -1, selected)
        fill = l.fill; text = l.text; detail = l.detail
    }
}
