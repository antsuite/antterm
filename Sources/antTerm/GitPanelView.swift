import AppKit
import GitKit
import SwiftUI
import TerminalCore

/// Aloja SwiftUI y reserva ⌘↩ para confirmar solo cuando se escribe en el panel.
final class GitPanelHost: NSHostingView<GitPanelView> {
    private let model: GitPanelModel
    init(model: GitPanelModel) { self.model = model; super.init(rootView: GitPanelView(m: model)); sizingOptions = [] }
    required init(rootView: GitPanelView) { model = rootView.m; super.init(rootView: rootView) }
    required init?(coder: NSCoder) { fatalError() }
    override func performKeyEquivalent(with e: NSEvent) -> Bool {
        guard let r = window?.firstResponder as? NSView, r.isDescendant(of: self) else { return false }
        let f = e.modifierFlags.intersection([.command, .shift, .option, .control])
        if f == .command, e.keyCode == 36, model.tab == .changes { model.commit(); return true }
        return super.performKeyEquivalent(with: e)
    }
    override func cancelOperation(_ s: Any?) { model.focusTerminal() }
}

private let laneColors: [Color] = [.blue, .orange, .green, .purple, .pink, .teal, .yellow, .red]
private func laneColor(_ i: Int) -> Color { laneColors[i % laneColors.count] }

/// Sin @State: el estado vive en el modelo (y así compila solo con las Command Line Tools).
struct GitPanelView: View {
    @ObservedObject var m: GitPanelModel

    var body: some View {
        VStack(spacing: 0) {
            if m.repo == nil {
                VStack(spacing: 8) {
                    Image(systemName: "arrow.triangle.branch").font(.largeTitle).foregroundStyle(.tertiary)
                    Text(tr("git.no_repository")).font(.headline)
                    Text(LocalizedStringKey(tr("git.no_repository_hint"))).font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
                }.padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                header.padding(12)
                if m.snap.base != nil { OriginView(m: m).padding(.horizontal, 12).padding(.bottom, 10) }
                if let op = m.snap.operation { banner(op).padding(.horizontal, 12).padding(.bottom, 10) }
                Picker(tr("git.section"), selection: $m.tab) {
                    Text(tr("git.graph")).tag(GitPanelModel.Tab.graph)
                    Text(m.snap.changes.isEmpty ? tr("git.changes") : tr("git.changes_count", ["count": m.snap.changes.count])).tag(GitPanelModel.Tab.changes)
                    Text("PR").tag(GitPanelModel.Tab.pr)
                }.pickerStyle(.segmented).labelsHidden().padding(.horizontal, 12).padding(.bottom, 8)
                Divider()
                switch m.tab {
                case .graph: GraphView(m: m)
                case .changes: ChangesView(m: m)
                case .pr: PRView(m: m)
                }
                status
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Color(nsColor: m.background))
        .font(.system(size: 12))
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Text((m.repo.map { $0.root as NSString })?.lastPathComponent ?? "").font(.system(size: 14, weight: .semibold)).lineLimit(1).truncationMode(.middle)
                Spacer()
                if m.busy != nil { ProgressView().controlSize(.small) }
                Menu {
                    Button(tr("git.refresh_panel")) { m.refresh(); m.reloadPR() }
                    Divider()
                    Button(tr("git.pull_rebase")) { m.pull(.rebase) }.disabled(m.snap.upstream == nil)
                    Button(tr("git.pull_merge")) { m.pull(.merge) }.disabled(m.snap.upstream == nil)
                    Button(tr("git.force_menu")) { m.forcePush() }.disabled(!m.snap.isPublished)
                    Divider()
                    Button(tr("git.stash")) { m.stash() }.disabled(m.snap.changes.isEmpty || m.snap.head == nil)
                    Button(tr("git.stash_pop", ["count": m.snap.stashes])) { m.stashPop() }.disabled(m.snap.stashes == 0)
                    Button(tr("git.undo_menu")) { m.undoCommit() }.disabled(m.snap.commits.first(where: { $0.id == m.snap.head })?.parents.isEmpty ?? true)
                } label: { Image(systemName: "ellipsis.circle") }
                    .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize().accessibilityLabel(tr("git.more_actions"))
            }
            Menu {
                Button(tr("git.new_branch_menu")) { m.newBranch() }
                Section(tr("git.local")) { ForEach(m.snap.branches.filter { !$0.isRemote && $0.name != m.snap.branch }.prefix(30)) { b in Button(b.name) { m.switchTo(b) } } }
                Section(tr("git.remote")) { ForEach(m.snap.branches.filter(\.isRemote).prefix(30)) { b in Button(b.name) { m.switchTo(b) } } }
            } label: { Label(m.snap.branch ?? tr("git.detached_at", ["commit": m.snap.head?.prefix(7) ?? ""]), systemImage: "arrow.triangle.branch").lineLimit(1) }
                .help(tr("git.switch_branch")).accessibilityLabel(m.snap.branch.map { tr("git.current_branch", ["branch": $0]) } ?? tr("git.no_branch"))
            HStack(spacing: 6) {
                Button { m.fetch() } label: { Text("Fetch") }.disabled(m.snap.remote == nil)
                Button { m.pull() } label: { Text(m.snap.behind > 0 ? "Pull ↓\(m.snap.behind)" : "Pull") }.disabled(m.snap.upstream == nil)
                    .help(tr("git.pull_help"))
                Button { m.push() } label: { Text(!m.snap.isPublished ? tr("git.publish") : m.snap.ahead > 0 ? "Push ↑\(m.snap.ahead)" : "Push") }
                    .disabled(m.snap.remote == nil || m.snap.branch == nil || m.snap.head == nil)
            }.controlSize(.small).disabled(m.busy != nil)
        }
    }

    private func banner(_ op: GitKit.Operation) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Label(m.snap.conflicts > 0 ? tr("git.in_progress_conflicts", ["operation": op.rawValue, "count": m.snap.conflicts]) : tr("git.in_progress", ["operation": op.rawValue]), systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            HStack {
                Button(tr("git.continue")) { m.resolve(.continue) }.disabled(m.snap.conflicts > 0)
                if op != .merge { Button(tr("git.skip")) { m.resolve(.skip) } }
                Button(tr("git.abort")) { m.resolve(.abort) }
            }.controlSize(.small).disabled(m.busy != nil)
        }.padding(8).frame(maxWidth: .infinity, alignment: .leading).background(.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
    }

    @ViewBuilder private var status: some View {
        if let b = m.busy { Divider(); Text(b).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading).padding(8) }
        else if let n = m.notice {
            Divider()
            HStack(alignment: .top) {
                Image(systemName: n.isError ? "xmark.octagon.fill" : "checkmark.circle.fill").foregroundStyle(n.isError ? .red : .green)
                ScrollView { Text(n.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: n.isError ? 110 : 18).fixedSize(horizontal: false, vertical: true)
                Button { m.notice = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).accessibilityLabel(tr("common.dismiss"))
            }.padding(8)
        }
    }
}

/// De dónde sale la rama: la base, el punto de bifurcación y los commits de cada lado.
private struct OriginView: View {
    @ObservedObject var m: GitPanelModel
    var body: some View {
        if let b = m.snap.base {
            VStack(alignment: .leading, spacing: 6) {
                Canvas { c, s in
                    let y1 = s.height - 9, y0: CGFloat = 9, fork = s.width * 0.3
                    var base = Path(); base.move(to: CGPoint(x: 0, y: y1)); base.addLine(to: CGPoint(x: s.width, y: y1))
                    c.stroke(base, with: .color(.orange), lineWidth: 2)
                    var br = Path(); br.move(to: CGPoint(x: fork, y: y1))
                    br.addCurve(to: CGPoint(x: fork + 34, y: y0), control1: CGPoint(x: fork + 18, y: y1), control2: CGPoint(x: fork + 14, y: y0))
                    br.addLine(to: CGPoint(x: s.width, y: y0)); c.stroke(br, with: .color(.blue), lineWidth: 2)
                    func dots(_ n: Int, _ y: CGFloat, _ from: CGFloat, _ color: Color) {
                        let k = min(n, 6)
                        for i in 0..<k { let x = from + (s.width - 6 - from) * CGFloat(i + 1) / CGFloat(k); c.fill(Path(ellipseIn: CGRect(x: x - 4, y: y - 4, width: 8, height: 8)), with: .color(color)) }
                    }
                    dots(b.ahead, y0, fork + 34, .blue); dots(b.behind, y1, fork + 34, .orange)
                    let f = Path(ellipseIn: CGRect(x: fork - 5, y: y1 - 5, width: 10, height: 10))
                    c.fill(f, with: .color(Color(nsColor: m.background))); c.stroke(f, with: .color(.orange), lineWidth: 2)
                }.frame(height: 38).accessibilityHidden(true)
                HStack(spacing: 4) {
                    Text(tr("git.branched_from")).foregroundStyle(.secondary)
                    Menu(b.name) {
                        Button(tr("git.detect_base")) { m.chooseBase(nil) }
                        Divider()
                        ForEach(m.snap.branches.filter { $0.name != m.snap.branch }.prefix(40)) { x in Button(x.name) { m.chooseBase(x.name) } }
                    }.menuStyle(.borderlessButton).fixedSize().foregroundStyle(.orange)
                    Text(tr("git.at_commit", ["commit": b.mergeBase.prefix(7)])).foregroundStyle(.secondary).font(.system(size: 11, design: .monospaced))
                    Spacer()
                    if b.behind > 0 {
                        Menu(tr("git.update")) {
                            Button(tr("git.rebase_menu", ["branch": b.name])) { m.rebase() }
                            Button(tr("git.merge_menu", ["branch": b.name])) { m.mergeBase() }
                        }.menuStyle(.borderlessButton).fixedSize().disabled(m.busy != nil || m.snap.operation != nil)
                    }
                }.lineLimit(1)
                Text(tr("git.own_commits", ["n": b.ahead, "behind": b.behind]) + (b.source == .defaultBranch ? " · " + tr("git.assumed_base") : ""))
                    .foregroundStyle(.secondary).font(.system(size: 11))
                    .help(tr("git.base_help"))
            }.padding(8).background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 6))
        }
    }
}

private struct GraphView: View {
    @ObservedObject var m: GitPanelModel
    private static let rowHeight: CGFloat = 38, step: CGFloat = 12

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Menu {
                    Button(tr("git.scope_branch")) { m.scope = .branch }
                    Button(tr("git.scope_all")) { m.scope = .all }
                    Menu(tr("git.compare_menu")) { ForEach(m.snap.branches.filter { $0.name != m.snap.branch }.prefix(40)) { b in Button(b.name) { m.scope = .compare(b.name) } } }
                } label: { Text(scopeName) }.menuStyle(.borderlessButton).fixedSize()
                Spacer()
                if !m.selection.isEmpty { Text(tr("git.selected", ["count": m.selection.count])).foregroundStyle(.secondary) }
            }.padding(.horizontal, 12).padding(.vertical, 6)
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(Array(zip(m.snap.commits, m.rows)), id: \.0.id) { c, r in row(c, r) }
                    if m.snap.hasMore { Button(tr("git.load_more")) { m.loadMore() }.padding(8) }
                }
                if m.snap.head == nil { Text(tr("git.no_commits")).foregroundStyle(.secondary).padding(24) }
            }
            if !m.selected.isEmpty { actions }
        }
    }
    private var scopeName: String {
        switch m.scope { case .branch: return tr("git.scope_branch"); case .all: return tr("git.scope_all"); case .compare(let b): return tr("git.comparing", ["branch": b]) }
    }

    private func row(_ c: Commit, _ r: GraphRow) -> some View {
        let lanes = CGFloat(min(max(r.width, 1), 9)) * Self.step + 6
        let own = m.snap.own.contains(c.id), fork = m.snap.base?.mergeBase == c.id, selected = m.selection.contains(c.id)
        return HStack(spacing: 6) {
            Canvas { g, s in
                func x(_ i: Int) -> CGFloat { CGFloat(i) * Self.step + 9 }
                let mid = s.height / 2
                for seg in r.segments {
                    let a = CGPoint(x: x(seg.from), y: seg.top ? 0 : mid), b = CGPoint(x: x(seg.to), y: seg.top ? mid : s.height)
                    var p = Path(); p.move(to: a)
                    if a.x == b.x { p.addLine(to: b) } else { p.addCurve(to: b, control1: CGPoint(x: a.x, y: (a.y + b.y) / 2), control2: CGPoint(x: b.x, y: (a.y + b.y) / 2)) }
                    g.stroke(p, with: .color(laneColor(seg.color)), lineWidth: 2)
                }
                let dot = Path(ellipseIn: CGRect(x: x(r.column) - 5, y: mid - 5, width: 10, height: 10))
                g.fill(dot, with: .color(c.id == m.snap.head ? .white : c.parents.count > 1 ? Color(nsColor: m.background) : laneColor(r.color)))
                g.stroke(dot, with: .color(laneColor(r.color)), lineWidth: 2)
            }.frame(width: lanes, height: Self.rowHeight).clipped()
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 4) {
                    if fork { chip(tr("git.base_chip"), .orange, "arrow.triangle.branch") }
                    ForEach(c.refs.prefix(2), id: \.self) { ref in chip(ref.name, ref.kind == .head ? .blue : ref.kind == .local ? .green : ref.kind == .tag ? .yellow : .gray, ref.kind == .tag ? "tag" : nil) }
                    if c.refs.count > 2 { Text("+\(c.refs.count - 2)").foregroundStyle(.secondary).font(.system(size: 10)) }
                    Text(c.subject).lineLimit(1).fontWeight(own ? .medium : .regular).foregroundStyle(own || m.snap.base == nil ? .primary : .secondary)
                }
                Text("\(c.short) · \(c.author) · \(Self.age(c.date))").font(.system(size: 10)).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(.leading, 6).padding(.trailing, 8).frame(height: Self.rowHeight)
        .background(selected ? Color.accentColor.opacity(0.25) : .clear).contentShape(Rectangle())
        .onTapGesture(count: 2) { m.showCommit(c) }
        .simultaneousGesture(TapGesture().onEnded { m.toggle(c, extend: NSEvent.modifierFlags.contains(.command)) })
        .contextMenu {
            Button(tr("git.view_changes")) { m.showCommit(c) }
            Button(tr("git.copy_hash")) { m.copy(c.id) }
            Divider()
            Button(tr("git.cherry_pick_here")) { m.cherryPick([c]) }
            Button(tr("git.revert_menu")) { m.revert([c]) }
            Button(tr("git.branch_here")) { m.newBranch(at: c) }
            Button(tr("git.go_to_commit")) { m.detach(c) }
        }
        .accessibilityElement(children: .combine).accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { m.toggle(c, extend: false) }
        .help(tr("git.graph_help"))
    }
    private func chip(_ t: String, _ c: Color, _ icon: String? = nil) -> some View {
        HStack(spacing: 2) { if let icon { Image(systemName: icon).font(.system(size: 8)) }; Text(t).lineLimit(1).truncationMode(.middle) }
            .font(.system(size: 10, weight: .medium)).padding(.horizontal, 5).padding(.vertical, 1).background(c.opacity(0.25), in: Capsule()).frame(maxWidth: 120, alignment: .leading).fixedSize(horizontal: true, vertical: false)
    }
    private static func age(_ d: Date) -> String { Date().timeIntervalSince(d) < 60 ? tr("git.now") : relative.localizedString(for: d, relativeTo: Date()) }
    private static let relative: RelativeDateTimeFormatter = { let f = RelativeDateTimeFormatter(); f.unitsStyle = .short; f.locale = Locale(identifier: Language.current); return f }()

    private var actions: some View {
        let c = m.selected, onBranch = c.allSatisfy { m.snap.own.contains($0.id) || $0.id == m.snap.head }
        return VStack(spacing: 0) {
            Divider()
            HStack {
                Button(c.count == 1 ? "Cherry-pick" : "Cherry-pick (\(c.count))") { m.cherryPick(c) }.disabled(onBranch).help(onBranch ? tr("git.already_here") : tr("git.cherry_pick_help"))
                Button(tr("git.revert_menu")) { m.revert(c) }
                if c.count == 1 { Button(tr("git.branch_menu")) { m.newBranch(at: c[0]) }; Button(tr("git.view")) { m.showCommit(c[0]) } }
                Spacer()
            }.controlSize(.small).padding(8).disabled(m.busy != nil || m.snap.operation != nil)
        }
    }
}

private struct ChangesView: View {
    @ObservedObject var m: GitPanelModel
    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    section(tr("git.staged", ["count": m.snap.staged.count]), m.snap.staged, staged: true)
                    section(tr("git.unstaged", ["count": m.snap.unstaged.count]), m.snap.unstaged, staged: false)
                    if m.snap.changes.isEmpty {
                        Label(tr("git.nothing"), systemImage: "checkmark.circle").foregroundStyle(.secondary).frame(maxWidth: .infinity).padding(24)
                    }
                }
            }
            Divider()
            VStack(alignment: .leading, spacing: 8) {
                ZStack(alignment: .topLeading) {
                    TextEditor(text: $m.message).font(.system(size: 12, design: .monospaced)).scrollContentBackground(.hidden).padding(4).accessibilityLabel(tr("git.message"))
                    if m.message.isEmpty { Text(tr("git.message")).foregroundStyle(.tertiary).padding(.leading, 9).padding(.top, 4).allowsHitTesting(false) }
                }.frame(height: 72).background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 6))
                HStack {
                    Toggle(tr("git.amend"), isOn: $m.amend).disabled(m.snap.head == nil).help(tr("git.amend_help"))
                    Spacer()
                    let first = m.message.prefix { $0 != "\n" }.count
                    if first > 50 { Text("\(first)").foregroundStyle(first > 72 ? .orange : .secondary).help(tr("git.title_help")) }
                    Button(tr("git.commit_push")) { m.commit(push: true) }.disabled(!m.canCommit || m.snap.remote == nil || m.snap.branch == nil || m.amend)
                    Button("Commit") { m.commit() }.buttonStyle(.borderedProminent).disabled(!m.canCommit).help("⌘↩")
                }.controlSize(.small)
            }.padding(10)
        }
    }
    @ViewBuilder private func section(_ title: String, _ files: [FileChange], staged: Bool) -> some View {
        if !files.isEmpty {
            HStack {
                Text(title).font(.system(size: 11, weight: .semibold)).foregroundStyle(.secondary)
                Spacer()
                Button(staged ? tr("git.unstage_all") : tr("git.stage_all")) { staged ? m.unstage(files) : m.stageAll() }.buttonStyle(.link).font(.system(size: 11)).disabled(m.busy != nil)
            }.padding(.horizontal, 12).padding(.top, 8).padding(.bottom, 4)
            // Un archivo puede estar en ambas secciones: el identificador incluye sección y estado,
            // o SwiftUI reutilizaría la fila con las acciones de la otra.
            ForEach(files.prefix(500).map { (key: "\(staged)|\($0.index)\($0.worktree)|\($0.path)", file: $0) }, id: \.key) { row($0.file, staged) }
            if files.count > 500 { Text(tr("git.more_files", ["count": files.count - 500])).foregroundStyle(.secondary).padding(.horizontal, 12) }
        }
    }
    private func row(_ f: FileChange, _ staged: Bool) -> some View {
        let letter = f.isConflict ? "!" : f.isUntracked ? "N" : String(staged ? f.index : f.worktree)
        let color: Color = f.isConflict ? .orange : letter == "D" ? .red : letter == "N" || letter == "A" ? .green : letter == "R" ? .purple : .yellow
        let name = (f.path as NSString).lastPathComponent, dir = (f.path as NSString).deletingLastPathComponent
        return HStack(spacing: 6) {
            Button { staged ? m.unstage([f]) : m.stage([f]) } label: { Image(systemName: staged ? "checkmark.square.fill" : "square") }
                .buttonStyle(.plain).disabled(m.busy != nil).accessibilityLabel(staged ? tr("git.unstage_file", ["path": f.path]) : f.isConflict ? tr("git.resolve_file", ["path": f.path]) : tr("git.stage_file", ["path": f.path]))
            Text(letter).font(.system(size: 11, weight: .bold, design: .monospaced)).foregroundStyle(color).frame(width: 12)
            Text(name.isEmpty ? f.path : name).lineLimit(1).truncationMode(.middle)
            Text(dir).foregroundStyle(.secondary).font(.system(size: 11)).lineLimit(1).truncationMode(.head)
            Spacer(minLength: 0)
            if !staged && !f.isConflict {
                Button { m.discard(f) } label: { Image(systemName: "arrow.uturn.backward") }.buttonStyle(.plain).foregroundStyle(.secondary).disabled(m.busy != nil).help(tr("git.discard_menu")).accessibilityLabel(tr("git.discard_file", ["path": f.path]))
            }
        }.padding(.horizontal, 12).frame(height: 24).contentShape(Rectangle())
            .onTapGesture { m.showDiff(f, staged: staged) }.help(f.path)
    }
}

private struct PRView: View {
    @ObservedObject var m: GitPanelModel
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                if m.host == nil { info(tr("pr.no_host")) }
                else if m.snap.branch == nil || m.snap.base == nil { info(tr("pr.switch")) }
                else if !m.usesGH { info(tr("pr.needs_gh")); web }
                else {
                    switch m.pr {
                    case .unknown, .loading: HStack { ProgressView().controlSize(.small); Text(tr("pr.loading")).foregroundStyle(.secondary) }
                    case .failed(let e): Label(tr("pr.failed"), systemImage: "exclamationmark.triangle").foregroundStyle(.orange); Text(e).foregroundStyle(.secondary).textSelection(.enabled); HStack { Button(tr("pr.retry")) { m.reloadPR() }; web }
                    case .found(let p): card(p); if p.state != "OPEN" { Divider(); form }
                    case .none: form
                    }
                }
            }.padding(12).frame(maxWidth: .infinity, alignment: .leading)
        }
    }
    private func info(_ t: String) -> some View { Text(LocalizedStringKey(t)).foregroundStyle(.secondary) }
    @ViewBuilder private var web: some View { if m.webPR != nil { Button(tr("pr.create_web")) { m.openWeb(m.webPR) } } }

    private func card(_ p: PullRequest) -> some View {
        let state = p.isDraft && p.state == "OPEN" ? tr("pr.draft") : ["OPEN": tr("pr.open"), "MERGED": tr("pr.merged"), "CLOSED": tr("pr.closed")][p.state] ?? p.state
        let review = ["APPROVED": tr("pr.approved"), "CHANGES_REQUESTED": tr("pr.changes_requested"), "REVIEW_REQUIRED": tr("pr.review_required")][p.review]
        return VStack(alignment: .leading, spacing: 8) {
            Text("\(p.title) ").font(.system(size: 13, weight: .semibold)) + Text("#\(String(p.number))").foregroundStyle(.secondary)
            Text(tr("pr.state", ["state": state, "base": p.base])).foregroundStyle(.secondary)
            if let review { Label(review, systemImage: p.review == "APPROVED" ? "checkmark.seal" : "person.crop.circle.badge.clock") }
            if p.passed + p.failed + p.pending > 0 {
                HStack(spacing: 10) {
                    if p.failed > 0 { Label(tr("pr.checks_failed", ["count": p.failed]), systemImage: "xmark.circle.fill").foregroundStyle(.red) }
                    if p.pending > 0 { Label(tr("pr.checks_pending", ["count": p.pending]), systemImage: "clock.fill").foregroundStyle(.yellow) }
                    if p.passed > 0 { Label(tr("pr.checks_passed", ["count": p.passed]), systemImage: "checkmark.circle.fill").foregroundStyle(.green) }
                }
            }
            HStack { Button(tr("pr.open_github")) { m.openWeb(URL(string: p.url)) }; Button(tr("pr.refresh")) { m.reloadPR() } }.controlSize(.small)
        }
    }
    private var form: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(tr("pr.new", ["branch": m.snap.branch ?? "", "base": m.prBase])).font(.system(size: 12, weight: .semibold))
            if m.snap.base?.ahead == 0 { info(tr("pr.no_commits")) }
            TextField(tr("pr.title"), text: $m.prTitle).textFieldStyle(.roundedBorder)
            TextEditor(text: $m.prBody).font(.system(size: 12)).scrollContentBackground(.hidden).padding(4).frame(height: 130)
                .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 6)).accessibilityLabel(tr("pr.description"))
            Toggle(tr("pr.draft"), isOn: $m.prDraft)
            HStack {
                Button(tr("pr.create")) { m.createPR() }.buttonStyle(.borderedProminent).disabled(m.busy != nil || m.prTitle.isEmpty || m.snap.base?.ahead == 0)
                web
            }.controlSize(.small)
        }.onAppear { m.fillPR() }
    }
}
