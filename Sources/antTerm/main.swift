import AppKit
import TerminalCore

var args = Array(CommandLine.arguments.dropFirst())
func value(_ flag: String) -> String? {
    guard let i = args.firstIndex(of: flag), i + 1 < args.count else { return nil }
    return args[i + 1]
}
if args.contains("--version") { print("antTerm \(antVersion)"); exit(0) }
if args.contains("--help") {
    print("antTerm [--config RUTA] [--smoke-test CARPETA] [--version]\nConfiguración: \(Config.defaultPath)"); exit(0)
}
if let c = value("--config") { setenv("ANTTERM_CONFIG", (c as NSString).expandingTildeInPath, 1) }
// La prueba de humo compara textos en español.
if args.contains("--smoke-test"), getenv("ANTTERM_LANGUAGE").map({ $0.pointee == 0 }) ?? true { setenv("ANTTERM_LANGUAGE", "es", 1) }
Language.start()

let app = NSApplication.shared
app.setActivationPolicy(.regular)
AppDelegate.shared.smokeDirectory = value("--smoke-test")
app.delegate = AppDelegate.shared
app.run()
