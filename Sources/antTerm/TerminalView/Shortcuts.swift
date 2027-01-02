import AppKit
import TerminalCore

enum Shortcuts {
    private static let keyNames: [UInt16: String] = [
        36: "enter", 76: "enter", 48: "tab", 53: "escape", 51: "backspace", 117: "delete", 123: "left", 124: "right", 125: "down", 126: "up",
        115: "home", 119: "end", 116: "pageup", 121: "pagedown", 114: "insert", 49: "space",
        122: "f1", 120: "f2", 99: "f3", 118: "f4", 96: "f5", 97: "f6", 98: "f7", 100: "f8", 101: "f9", 109: "f10", 103: "f11", 111: "f12"]

    static func action(for e: NSEvent, in c: Config) -> String? {
        let f = e.modifierFlags
        var m: Set<String> = []
        if f.contains(.command) { m.insert("cmd") }
        if f.contains(.option) { m.insert("alt") }
        if f.contains(.control) { m.insert("ctrl") }
        if f.contains(.shift) { m.insert("shift") }
        if let n = keyNames[e.keyCode] { return c.keybinds[KeyTrigger(mods: m, key: n)] }
        // Tecla base, o el carácter que produce ⇧ (p. ej. «=» en un teclado español).
        if let b = e.characters(byApplyingModifiers: [])?.lowercased(), let a = c.keybinds[KeyTrigger(mods: m, key: b)] { return a }
        if m.contains("shift"), m.count > 1, let s = e.characters(byApplyingModifiers: .shift)?.lowercased(), s.first?.isLetter == false {
            return c.keybinds[KeyTrigger(mods: m.subtracting(["shift"]), key: s)]
        }
        return nil
    }
    /// Equivalente de menú para mostrar el atajo.
    static func menuKey(_ t: KeyTrigger) -> (String, NSEvent.ModifierFlags) {
        var f: NSEvent.ModifierFlags = []
        if t.mods.contains("cmd") { f.insert(.command) }
        if t.mods.contains("alt") { f.insert(.option) }
        if t.mods.contains("ctrl") { f.insert(.control) }
        if t.mods.contains("shift") { f.insert(.shift) }
        let named: [String: Int] = ["up": NSUpArrowFunctionKey, "down": NSDownArrowFunctionKey, "left": NSLeftArrowFunctionKey, "right": NSRightArrowFunctionKey,
                                    "home": NSHomeFunctionKey, "end": NSEndFunctionKey, "pageup": NSPageUpFunctionKey, "pagedown": NSPageDownFunctionKey,
                                    "enter": 13, "tab": 9, "escape": 27, "backspace": 8, "delete": NSDeleteFunctionKey, "space": 32]
        if let v = named[t.key] { return (String(Unicode.Scalar(UInt32(v))!), f) }
        if t.key.hasPrefix("f"), let n = Int(t.key.dropFirst()) { return (String(Unicode.Scalar(UInt32(NSF1FunctionKey + n - 1))!), f) }
        return (t.key, f)
    }
}
