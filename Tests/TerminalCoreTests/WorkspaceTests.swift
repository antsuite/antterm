import Foundation
import Testing
import TerminalCore

@Test func workspaceRoundTrip() throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    let entry = HistoryEntry(id: "abc", title: "secret", name: "Proyecto", color: nil, pinned: true, tabGroup: "grupo",
                             layout: .split(axis: .horizontal, ratio: 0.4, a: .one(1), b: .one(0)),
                             panes: [.init(directory: "/tmp", command: "secret"), .init(directory: nil, command: nil)],
                             updated: 0, closed: nil, group: "", order: 0, byApp: false)
    try Workspace.save([(1, [(0, entry), (1, entry)]), (0, [(0, entry)])], to: url.path)
    let windows = try Workspace.load(url.path)
    #expect(windows.count == 2)
    #expect(windows[0].selected == 1)
    let tab = windows[0].tabs[1]
    #expect(tab.active == 1)
    #expect(tab.entry.layout == entry.layout)
    #expect(tab.entry.panes[0].directory == "/tmp")
    #expect(tab.entry.pinned && tab.entry.tabGroup == "grupo")
    #expect(try !String(contentsOf: url, encoding: .utf8).contains("secret"))
    #expect(throws: HistoryStore.Failure.self) { try Workspace.save([], to: url.path) }
    #expect(try Workspace.load(url.path).count == 2)
}
