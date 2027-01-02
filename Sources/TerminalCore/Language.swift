import AntBridge
import Foundation

/// Los textos los tiene el motor: rust/core/locales.
public enum Language {
    /// Fija el idioma; hay que llamarla antes de pedir ningún texto. Devuelve el elegido, `es` o `en`.
    /// `system`: una app abierta desde Finder no recibe LANG.
    @discardableResult
    public static func start(_ system: [String] = Locale.preferredLanguages) -> String {
        var w = Writer(); w.strings(system)
        current = string(w.data.withUnsafeBufferPointer { ant_language_start($0.baseAddress, $0.count) })!
        return current
    }
    /// El que devolvió `start`.
    public private(set) static var current = "es"

    /// La etiqueta del sistema con esa lengua, que conserva la región; si no hay, la lengua sola.
    public static func tag(for id: String, among system: [String]) -> String {
        system.first { $0.split(whereSeparator: { "-_".contains($0) }).first?.lowercased() == id } ?? id
    }
    /// Pide a macOS que sus menús y diálogos vayan en ese idioma. Solo en memoria: no toca las preferencias del usuario.
    /// Hay que llamarla antes de crear la aplicación y después de leer las lenguas del sistema.
    public static func tellSystem(_ id: String) {
        let d = UserDefaults.standard
        var arguments = d.volatileDomain(forName: UserDefaults.argumentDomain)
        arguments["AppleLanguages"] = [tag(for: id, among: Locale.preferredLanguages)]
        d.setVolatileDomain(arguments, forName: UserDefaults.argumentDomain)
    }
}
/// Un texto en el idioma elegido, con sus variables. `n` elige el plural.
public func tr(_ key: String, _ vars: [String: CustomStringConvertible] = [:]) -> String {
    var w = Writer()
    w.str(key); w.pairs(vars.mapValues(\.description))
    return string(w.data.withUnsafeBufferPointer { ant_text($0.baseAddress, $0.count) })!
}

public enum CommandPalette {
    public typealias Item = (action: String, title: String)

    public static func commands(_ query: String, pinned: Bool) -> [Item] {
        var r = Reader(query.lend { ant_palette($0, $1, pinned) })
        return r.list { ($0.str(), $0.str()) }
    }
}

public enum Updates {
    public static func check(automatic: Bool) -> String? { string(ant_check_updates(automatic)) }
}
