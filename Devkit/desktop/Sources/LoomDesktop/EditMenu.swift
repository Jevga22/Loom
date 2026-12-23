import Foundation
import LoomCore

struct EditMenu {
    enum Command {
        case undo, redo, cut, copy, paste, delete, selectAll, copyLink

        static let editing: [Command] = [.undo, .redo, .cut, .copy, .paste, .delete, .selectAll]

        var title: String {
            switch self {
            case .undo: return "Undo"
            case .redo: return "Redo"
            case .cut: return "Cut"
            case .copy: return "Copy"
            case .paste: return "Paste"
            case .delete: return "Delete"
            case .selectAll: return "Select All"
            case .copyLink: return "Copy Link"
            }
        }

        var opensGroup: Bool { self == .cut || self == .selectAll }
    }

    static let width = 160.0
    static let row = 26.0
    static let inset = 5.0
    static let gap = 9.0

    let enabled: Set<Command>
    let frame: CGRect
    let rows: [(command: Command, frame: CGRect)]
    var selected: Command?
    var pressedInside = false
    private var keyboard = LoomMenuKeyboard(submenus: true)
    private(set) var copied: String?

    init(at p: CGPoint, copying text: String, link: Bool, in size: CGSize) {
        let command = link ? Command.copyLink : .copy
        self.init(at: p, commands: [command], enabled: [command], in: size)
        copied = text
    }

    init(at p: CGPoint, commands: [Command] = Command.editing, enabled: Set<Command>, in size: CGSize) {
        self.enabled = enabled
        var y = Self.inset
        let places = commands.map { command -> (Command, Double) in
            if command.opensGroup { y += Self.gap }
            defer { y += Self.row }
            return (command, y)
        }
        let height = y + Self.inset
        func fit(_ at: Double, _ length: Double, _ limit: Double) -> Double {
            max(0, at + length <= limit ? at : at - length >= 0 ? at - length : limit - length)
        }
        let origin = CGPoint(x: fit(Double(p.x), Self.width, Double(size.width)), y: fit(Double(p.y), height, Double(size.height)))
        frame = CGRect(origin: origin, size: CGSize(width: Self.width, height: height))
        rows = places.map { ($0, CGRect(x: Double(origin.x) + Self.inset, y: Double(origin.y) + $1, width: Self.width - Self.inset * 2, height: Self.row)) }
    }

    func command(at p: CGPoint) -> Command? {
        rows.first { $0.frame.contains(p) && enabled.contains($0.command) }?.command
    }

    private var entries: [LoomMenuEntry] { rows.map { LoomMenuEntry(title: $0.command.title, enabled: enabled.contains($0.command)) } }
    private var selectedRow: Int? { rows.firstIndex { $0.command == selected } }

    mutating func press(_ key: String?) -> LoomMenuKeyboard.Action {
        if key == "space" { return .consume }
        let action = keyboard.press(LoomMenuKeyPress(key: key), entries: entries, selected: selectedRow)
        if case let .select(row) = action { selected = row.map { rows[$0].command } }
        return action
    }

    mutating func type(_ text: String, at time: Double) {
        if case let .search(row?) = keyboard.type(text, at: time, entries: entries, selected: selectedRow) { selected = rows[row].command }
    }
}

extension Painter {
    func paint(_ menu: EditMenu, on canvas: Canvas) {
        let radii = Radii(8), face = palette.face(.init())
        canvas.shadow(menu.frame, radius: 8, dx: 0, dy: 4, blur: 14, Ink(0, 0, 0, 0.24))
        canvas.fill(menu.frame, radii, palette.ink(.token("card"), "card").opaque(1), border: 0.5, borderInk: palette.ink(.token("separator"), "separator"))
        for (command, frame) in menu.rows {
            if command.opensGroup {
                canvas.fill(CGRect(x: frame.minX + 5, y: frame.minY - CGFloat(EditMenu.gap / 2), width: frame.width - 10, height: 1), palette.ink(.token("separator"), "separator"))
            }
            let selected = menu.selected == command
            if selected { canvas.fill(frame, Radii(5), palette.ink(.token("accent"), "accent")) }
            let ink = selected ? Ink(1, 1, 1) : palette.ink(.token("text"), "text").faded(menu.enabled.contains(command) ? 1 : 0.35)
            let title = type.line(command.title, face, ink)
            canvas.text(title, x: Double(frame.minX) + 10, y: Double(frame.midY - title.size.height / 2), width: Double(frame.width) - 20, align: .start)
        }
    }
}
