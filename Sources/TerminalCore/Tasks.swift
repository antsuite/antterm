import AntBridge

/// Una tarea del proyecto: rust/core/src/tasks.rs.
public struct ProjectTask: Identifiable, Equatable, Sendable {
    public let id: String, name: String, detail: String, source: String, command: String
    /// Le faltan parámetros: se escribe sin ejecutar.
    public let needsArguments: Bool
    /// Lo que se escribe en el shell.
    public var text: String { needsArguments ? command + " " : command }

    /// Las que se pueden lanzar desde una carpeta. Toca el disco.
    public static func find(_ directory: String) -> [ProjectTask] {
        var r = Reader(directory.lend { ant_tasks_find($0, $1) })
        return r.list { ProjectTask(id: $0.str(), name: $0.str(), detail: $0.str(), source: $0.str(), command: $0.str(), needsArguments: $0.bool()) }
    }
    /// Las que coinciden, las mejores primero. `recent`: identificadores, el último delante.
    public static func matching(_ all: [ProjectTask], _ query: String, recent: [String]) -> [ProjectTask] {
        var w = Writer()
        w.list(all) { w, t in [t.id, t.name, t.detail, t.source, t.command].forEach { w.str($0) }; w.bool(t.needsArguments) }
        w.str(query); w.strings(recent)
        var r = Reader(w.data.withUnsafeBufferPointer { ant_tasks_matching($0.baseAddress, $0.count) })
        return r.list { all[$0.int()] }
    }
}
extension Session {
    /// Escribe la tarea si el prompt está vacío, y la ejecuta si no le falta nada. Devuelve si lo hizo.
    public func runHere(_ t: ProjectTask) -> Bool { t.text.lend { ant_session_run_here(ptr, $0, $1, !t.needsArguments) } }
    /// Lo mismo en un shell recién abierto, cuando enseñe su prompt y desde esa carpeta.
    public func runWhenReady(_ t: ProjectTask, in directory: String) {
        t.text.lend { c, n in directory.lend { ant_session_run_when_ready(ptr, c, n, !t.needsArguments, $0, $1) } }
    }
}
