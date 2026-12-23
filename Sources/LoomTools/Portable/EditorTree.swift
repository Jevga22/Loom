import LoomCore

struct EditorTreeModel {
    enum Reload: Equatable {
        case cells
        case hierarchy
    }

    private weak var expandedRoot: Element?
    private var loadedGeneration: Int?

    mutating func reload(root: Element?, generation: Int?, hasOffscreenRows: @autoclosure () -> Bool) -> Reload {
        if let generation, root === expandedRoot, loadedGeneration == generation, hasOffscreenRows() {
            return .cells
        }
        loadedGeneration = generation
        return .hierarchy
    }

    mutating func initialExpansion(for root: Element?) -> Element? {
        guard let root, root !== expandedRoot else { return nil }
        expandedRoot = root
        return root
    }

    static func retainedSelection(_ selected: Element?, root: Element?) -> Element? {
        guard let selected, selected.parent != nil || selected === root else { return nil }
        return selected
    }

    static func ancestors(of element: Element) -> [Element] {
        var parents: [Element] = []
        var parent = element.parent
        while let current = parent {
            parents.append(current)
            parent = current.parent
        }
        return parents.reversed()
    }

    static func label(_ element: Element) -> String {
        let id = element.style.id
        return id.isEmpty ? "\(element.kind)" : "\(element.kind) #\(id)"
    }

    static func flags(_ element: Element) -> String {
        var flags: [String] = []
        if element.style.hidden { flags.append("hidden") } else if !element.rendered { flags.append("culled") }
        if element.isLazy { flags.append("lazy \(element.rowCount)") }
        return flags.joined(separator: " ")
    }

    static func rows<Row>(root: Element, limit: Int, makeRow: (Element, Int, Int) -> Row) -> [Row] {
        var rows: [Row] = []
        func visit(_ element: Element, depth: Int) {
            guard rows.count < limit else { return }
            rows.append(makeRow(element, rows.count, depth))
            for child in element.children { visit(child, depth: depth + 1) }
        }
        visit(root, depth: 0)
        return rows
    }
}
