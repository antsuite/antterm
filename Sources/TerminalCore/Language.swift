import AntBridge
import Foundation

/// Los textos los tiene el motor: rust/core/locales.
public enum Language {
    /// Fija el idioma; hay que llamarla antes de pedir ningún texto. Devuelve el elegido, `es` o `en`.
    /// `system`: una app abierta desde Finder no recibe LANG.
    @discardableResult
    public static func start(_ system: [String] = Locale.preferredLanguages) -> String {
        var w = Writer(); w.strings(system)
        return string(w.data.withUnsafeBufferPointer { ant_language_start($0.baseAddress, $0.count) })!
    }
}
/// Un texto en el idioma elegido, con sus variables. `n` elige el plural.
public func tr(_ key: String, _ vars: [String: CustomStringConvertible] = [:]) -> String {
    var w = Writer()
    w.str(key); w.pairs(vars.mapValues(\.description))
    return string(w.data.withUnsafeBufferPointer { ant_text($0.baseAddress, $0.count) })!
}
