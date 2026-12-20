import OnZyCore
import SwiftUI

struct StepRow: View {
    @ObservedObject var model: AppModel
    let step: Step
    private var isOpen: Bool { model.openSteps.contains(step.id) }
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button {
                if isOpen { model.openSteps.remove(step.id) } else { model.openSteps.insert(step.id) }
            } label: {
                HStack(spacing: 10) {
                    icon.frame(width: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(step.title).foregroundStyle(step.state == .waiting ? .secondary : .primary)
                        Text(step.role.name).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    if !step.notes.isEmpty { Image(systemName: "arrow.triangle.branch").foregroundStyle(.secondary).help(step.notes.joined(separator: "\n")) }
                    if step.state == .running, let live = model.live[step.id] {
                        TokenCount(value: step.usage.total + live.usage.total, estimated: true).font(.callout).foregroundStyle(.secondary).help("Tokeny, průběžný odhad")
                    } else if step.usage.total > 0 { Text(step.usage.total.grouped).font(.callout.monospacedDigit()).foregroundStyle(.secondary).help("Tokeny") }
                    if let ref = step.model { ModelBadge(ref: ref) } else if step.role == .photos { Text("v Macu, zdarma").font(.callout).foregroundStyle(.secondary) } else if step.role == .lookup { Text("bez tokenů").font(.callout).foregroundStyle(.secondary) }
                    Image(systemName: isOpen ? "chevron.down" : "chevron.right").font(.caption).foregroundStyle(.tertiary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if isOpen {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(step.notes.enumerated()), id: \.offset) { Text($0.element).font(.callout).foregroundStyle(.secondary) }
                    if !step.instructions.isEmpty { Text(step.instructions).font(.callout).foregroundStyle(.secondary).textSelection(.enabled) }
                    if !step.output.isEmpty { MarkdownText(step.output) }
                }
                .padding(.leading, 28)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
    }
    @ViewBuilder private var icon: some View {
        switch step.state {
        case .waiting: Image(systemName: "circle").foregroundStyle(.tertiary).accessibilityLabel("Čeká")
        case .running: ProgressView().controlSize(.small).accessibilityLabel("Běží")
        case .done: Image(systemName: "checkmark.circle.fill").foregroundStyle(.green).accessibilityLabel("Hotovo")
        case .failed: Image(systemName: "xmark.circle.fill").foregroundStyle(.red).accessibilityLabel("Selhalo")
        case .cancelled: Image(systemName: "minus.circle").foregroundStyle(.secondary).accessibilityLabel("Zastaveno")
        }
    }
}

struct ModelBadge: View {
    let ref: ModelRef
    var body: some View {
        Text(ref.label).font(.callout.weight(.medium)).foregroundStyle(ref.provider.color)
            .padding(.horizontal, 8).padding(.vertical, 3).background(ref.provider.color.opacity(0.13), in: Capsule())
    }
}

/// Renders headings, tables, code blocks and inline styles; enough for model answers without a dependency.
struct MarkdownText: View {
    private enum Block { case text(String), heading(String, Int), code(String), table([[String]]) }
    private let blocks: [Block]
    init(_ source: String) {
        var blocks: [Block] = [], buffer: [String] = [], code: [String]?
        func flush() {
            let t = buffer.joined(separator: "\n").trimmingCharacters(in: .newlines)
            if !t.isEmpty { blocks.append(.text(t)) }
            buffer = []
        }
        let lines = source.components(separatedBy: "\n")
        var i = 0
        while i < lines.count {
            let line = lines[i]
            i += 1
            if code == nil, i < lines.count, let head = Self.cells(line), lines[i].contains("-"),
               let rule = Self.cells(lines[i]), rule.allSatisfy({ $0.wholeMatch(of: #/:?-+:?/#) != nil }) {
                flush()
                var rows = [head]
                i += 1
                while i < lines.count, let row = Self.cells(lines[i]) { rows.append(row); i += 1 }
                blocks.append(.table(rows))
                continue
            }
            if line.trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                if let c = code { blocks.append(.code(c.joined(separator: "\n"))); code = nil } else { flush(); code = [] }
            } else if code != nil { code!.append(line) } else if let m = line.firstMatch(of: #/^(#{1,6}) +(.+)$/#) {
                flush(); blocks.append(.heading(String(m.2), m.1.count))
            } else { buffer.append(line) }
        }
        if let c = code { blocks.append(.code(c.joined(separator: "\n"))) }
        flush()
        self.blocks = blocks
    }
    /// Cells of a "| a | b |" row, or nil when the line is not a table row.
    private static func cells(_ line: String) -> [String]? {
        var t = line.trimmingCharacters(in: .whitespaces)
        guard t.hasPrefix("|"), t.count > 1 else { return nil }
        t = t.replacingOccurrences(of: "\\|", with: "\u{1}")
        t.removeFirst()
        if t.hasSuffix("|") { t.removeLast() }
        return t.components(separatedBy: "|").map { $0.replacingOccurrences(of: "\u{1}", with: "|").trimmingCharacters(in: .whitespaces) }
    }
    private func table(_ rows: [[String]]) -> some View {
        let columns = rows.map(\.count).max() ?? 0
        return Grid(alignment: .topLeading, horizontalSpacing: 16, verticalSpacing: 7) {
            ForEach(Array(rows.enumerated()), id: \.offset) { r, row in
                GridRow {
                    ForEach(0..<columns, id: \.self) { c in
                        inline(c < row.count ? row[c] : "").fontWeight(r == 0 ? .semibold : nil).fixedSize(horizontal: false, vertical: true)
                    }
                }
                if r < rows.count - 1 { Divider() }
            }
        }
        .padding(12).background(Theme.raised, in: RoundedRectangle(cornerRadius: 8))
    }
    private func inline(_ s: String) -> Text {
        Text((try? AttributedString(markdown: s, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(s))
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                switch block {
                case .text(let s): inline(s).lineSpacing(3)
                case .heading(let s, let level): inline(s).font(level < 3 ? .title3.weight(.semibold) : .headline)
                case .table(let rows): table(rows)
                case .code(let s):
                    ScrollView(.horizontal) { Text(s).font(.callout.monospaced()).padding(10) }
                        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 8))
                }
            }
        }
        .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
    }
}
