import AntBridge

/// Algo que parece una ruta en el texto del terminal: rust/core/src/places.rs. Hasta `resolve` no se sabe si existe.
public struct FilePlace: Equatable, Sendable {
    public let paths: [String], line: Int?, column: Int?, start: GridPoint, end: GridPoint, directory: String?
    public var span: SearchMatch { SearchMatch(start: start, end: end) }

    init(_ r: inout Reader) {
        paths = r.list { $0.str() }; line = r.opt { $0.int() }; column = r.opt { $0.int() }
        start = GridPoint(line: r.int(), col: r.int()); end = GridPoint(line: r.int(), col: r.int()); directory = r.text()
    }
    private func write(_ w: inout Writer) {
        w.strings(paths)
        for n in [line, column] { w.bool(n != nil); if let n { w.int(n) } }
        for p in [start, end] { w.int(p.line); w.int(p.col) }
        w.opt(directory)
    }
    /// El archivo, si existe. `fallback`: la carpeta del panel, si no se sabe la del comando. Toca el disco.
    public func resolve(_ fallback: String?) -> String? {
        var w = Writer(); write(&w); w.opt(fallback)
        return string(w.data.withUnsafeBufferPointer { ant_file_resolve($0.baseAddress, $0.count) })
    }
    /// Las que existen, sin repetir línea ni entrar en dependencias. Toca el disco.
    public static func errors(_ v: [FilePlace], _ fallback: String?) -> [(place: FilePlace, file: String)] {
        var w = Writer(); w.list(v) { $1.write(&$0) }; w.opt(fallback)
        var r = Reader(w.data.withUnsafeBufferPointer { ant_file_errors($0.baseAddress, $0.count) })
        return r.list { (v[$0.int()], $0.str()) }
    }
}
public enum Editor {
    public enum Result { case opened, inTerminal([String]), failed(String) }
    /// Puede tardar: no llamar en el hilo principal.
    public static func open(_ setting: String, _ file: String, line: Int?, column: Int?) -> Result {
        var w = Writer(); w.str(setting); w.str(file)
        for n in [line, column] { w.bool(n != nil); if let n { w.int(n) } }
        var r = Reader(w.data.withUnsafeBufferPointer { ant_editor_open($0.baseAddress, $0.count) })
        switch r.int() {
        case 0: return .opened
        case 1: return .inTerminal(r.list { $0.str() })
        default: return .failed(r.str())
        }
    }
}
extension Terminal {
    /// Lo que parece una ruta bajo un punto.
    public func place(at p: GridPoint) -> FilePlace? {
        var r = Reader(ant_term_place(ptr, Int64(p.line), Int64(p.col)))
        return r.opt { FilePlace(&$0) }
    }
    /// Las que llevan número de línea en la salida de una tarjeta.
    public func places(of card: UInt32) -> [FilePlace] { var r = Reader(ant_term_card_places(ptr, card)); return r.list { FilePlace(&$0) } }
    /// La tarjeta cuyos errores recorre el teclado.
    public func errorCard(_ selected: UInt32?) -> UInt32? {
        let id = ant_term_error_card(ptr, selected.map(Int64.init) ?? -1)
        return id < 0 ? nil : UInt32(id)
    }
}
