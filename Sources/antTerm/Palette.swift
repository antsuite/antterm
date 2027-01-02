import AppKit
import SwiftUI
import TerminalCore

extension Shortcuts {
    static func trigger(_ action: String, in config: Config) -> KeyTrigger? {
        let keys = config.keybinds.filter { $0.value == action || $0.value == action + ":1" }.keys
        return keys.min { ($0.mods.count, $0.key == "=" ? 1 : 0, $0.key) < ($1.mods.count, $1.key == "=" ? 1 : 0, $1.key) }
    }

    static func label(_ key: KeyTrigger) -> String {
        let mods = [("ctrl", "⌃"), ("alt", "⌥"), ("shift", "⇧"), ("cmd", "⌘")]
        let names = ["up": "↑", "down": "↓", "left": "←", "right": "→", "tab": "⇥", "enter": "↩",
                     "escape": "⎋", "backspace": "⌫", "pageup": "⇞", "pagedown": "⇟", "home": "↖", "end": "↘"]
        return mods.filter { key.mods.contains($0.0) }.map { $0.1 }.joined() + (names[key.key] ?? key.key.uppercased())
    }
}

final class PaletteModel: ObservableObject {
    @Published var query = "" { didSet { filter() } }
    @Published var index = 0
    private(set) var rows: [CommandPalette.Item] = []
    private let pinned: Bool
    let shortcuts: [String: String]
    var finish: (String?) -> Void = { _ in }

    init(config: Config, tab: TerminalTab, canReopen: Bool) {
        pinned = tab.pinned
        var keys: [String: String] = [:]
        for item in CommandPalette.commands("", pinned: pinned) {
            switch item.action {
            case "reopen_session" where !canReopen: continue
            case "new_tab_group" where config.tabGroups != "manual": continue
            case "ungroup_tab" where config.tabGroups != "manual" || tab.group == nil: continue
            default: keys[item.action] = Shortcuts.trigger(item.action, in: config).map(Shortcuts.label) ?? ""
            }
        }
        shortcuts = keys
        filter()
    }

    private func filter() {
        rows = CommandPalette.commands(query, pinned: pinned).filter { shortcuts[$0.action] != nil }
        index = 0
    }

    func move(_ delta: Int) { index = max(0, min(rows.count - 1, index + delta)) }
    var selected: String? { rows.indices.contains(index) ? rows[index].action : nil }
    func run() { if let selected { finish(selected) } }
}

final class PalettePanel: NSPanel {
    let model: PaletteModel
    private(set) var choice: String?

    init(config: Config, tab: TerminalTab, canReopen: Bool) {
        model = PaletteModel(config: config, tab: tab, canReopen: canReopen)
        super.init(contentRect: NSRect(x: 0, y: 0, width: 540, height: 380), styleMask: [.titled], backing: .buffered, defer: false)
        title = tr("palette.title")
        isReleasedWhenClosed = false
        let host = NSHostingView(rootView: PaletteView(model: model))
        host.sizingOptions = []
        contentView = host
        model.finish = { [weak self] action in
            guard let self, let parent = sheetParent else { return }
            choice = action
            parent.endSheet(self)
        }
    }

    override func sendEvent(_ e: NSEvent) {
        if e.type == .keyDown, e.modifierFlags.intersection([.command, .shift, .control, .option]).isEmpty,
           (firstResponder as? NSTextView)?.hasMarkedText() != true {
            switch e.keyCode {
            case 125: model.move(1); return
            case 126: model.move(-1); return
            case 36, 76: if !e.isARepeat { model.run() }; return
            case 53: model.finish(nil); return
            default: break
            }
        }
        super.sendEvent(e)
    }
    override func cancelOperation(_ sender: Any?) { model.finish(nil) }
}

private struct PaletteView: View {
    @ObservedObject var model: PaletteModel
    @FocusState private var searching: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(tr("palette.search"), text: $model.query).textFieldStyle(.plain).focused($searching)
            }.padding(14)
            Divider()
            if model.rows.isEmpty {
                Text(tr("palette.empty")).foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(spacing: 2) {
                            ForEach(model.rows, id: \.action) { item in
                                let selected = model.selected == item.action
                                Button { model.finish(item.action) } label: {
                                    HStack {
                                        Text(item.title)
                                        Spacer()
                                        Text(model.shortcuts[item.action] ?? "").foregroundStyle(.secondary)
                                    }.padding(.horizontal, 10).frame(height: 31).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .background(RoundedRectangle(cornerRadius: 6).fill(selected ? Color.accentColor.opacity(0.24) : .clear))
                                .accessibilityAddTraits(selected ? .isSelected : [])
                                .id(item.action)
                            }
                        }.padding(6)
                    }
                    .onChange(of: model.selected) { _, action in if let action { proxy.scrollTo(action) } }
                }
            }
            Divider()
            Text(tr("palette.help")).font(.caption).foregroundStyle(.secondary).padding(9)
        }.onAppear { searching = true }
    }
}
