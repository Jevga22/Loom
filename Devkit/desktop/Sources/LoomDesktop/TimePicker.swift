import Foundation
import LoomCore

struct TimeParts {
    var values: [Int]

    init(_ time: Value) {
        let fields = time.fields ?? [:]
        values = [fields["hours"]?.asInt ?? 0, fields["minutes"]?.asInt ?? 0]
        if let seconds = fields["seconds"]?.asInt { values.append(seconds) }
    }

    static func limit(_ index: Int) -> Int { index == 0 ? 23 : 59 }

    var digits: [String] { values.map(String.init).map { $0.count < 2 ? "0" + $0 : $0 } }

    var record: Value { ["hours": .int(values[0]), "minutes": .int(values[1]), "seconds": values.count > 2 ? .int(values[2]) : .null] }
}

struct TimeLayout {
    typealias Piece = (block: TextBlock, frame: CGRect)
    private(set) var fields: [Piece]
    private(set) var colons: [Piece]

    init(_ e: Element, _ type: Typesetter) {
        let size = e.frame.size, face = Face(family: Palette.system, size: 13, weight: 400)
        func piece(_ text: String, padding: CGSize = .zero) -> Piece {
            let block = type.line(text, face, Ink(0, 0, 0))
            let height = block.size.height + padding.height
            return (block, CGRect(x: 0, y: ((size.height - height) / 2).rounded(), width: block.size.width + padding.width, height: height))
        }
        let digits = TimeParts(e.style.markers).digits
        fields = digits.map { piece($0, padding: CGSize(width: 6, height: 4)) }
        colons = digits.dropFirst().map { _ in piece(":") }
        let hours = fields[0].frame.width, minutes = fields[1].frame.width, colon = colons[0].frame.width
        let middle = fields.count < 3 ? size.width - minutes - 30 : ((size.width - minutes) / 2).rounded()
        fields[0].frame.origin.x = middle - hours - colon - 5
        colons[0].frame.origin.x = middle - colon - 2
        fields[1].frame.origin.x = middle
        guard fields.count > 2 else { return }
        colons[1].frame.origin.x = middle + minutes + 3
        fields[2].frame.origin.x = middle + minutes + colon + 5
    }

    func field(at point: CGPoint) -> Int? { fields.firstIndex { $0.frame.contains(point) } }
}

final class TimeEntry {
    private(set) weak var element: Element?
    let session: UInt32
    private(set) var index: Int
    private var time: TimeParts
    private var replaces = true

    init(_ element: Element, index: Int, session: UInt32) {
        self.element = element
        self.index = index
        self.session = session
        time = TimeParts(element.style.markers)
    }

    func sync(_ element: Element) {
        let shown = TimeParts(element.style.markers)
        if index >= shown.values.count || shown.values[index] != time.values[index] { replaces = true }
        index = min(index, shown.values.count - 1)
        time = shown
    }

    func select(_ next: Int) {
        guard next != index else { return }
        index = next
        replaces = true
    }

    private func move(_ step: Int) { select((index + step + time.values.count) % time.values.count) }

    func key(_ name: String, back: Bool) {
        switch name {
        case "left": move(-1)
        case "right": move(1)
        case "tab": move(back ? -1 : 1)
        default: break
        }
    }

    func type(_ text: String) -> Value? {
        guard text.count == 1, let digit = text.first?.wholeNumberValue, digit < 10 else { return nil }
        let held = time.values[index]
        if !replaces, (1..<10).contains(held) {
            time.values[index] = min(held * 10 + digit, TimeParts.limit(index))
            move(1)
        } else {
            time.values[index] = digit
            replaces = false
        }
        return time.record
    }

    func adjust(_ part: Int, _ action: Access.Action, to value: Double) -> Value? {
        let held = time.values[part], limit = TimeParts.limit(part)
        switch action {
        case .increment: time.values[part] = held >= limit ? 0 : held + 1
        case .decrement: time.values[part] = held <= 0 ? limit : held - 1
        case .edit where value.isFinite: time.values[part] = Int(max(0, min(Double(limit), value)).rounded())
        default: return nil
        }
        guard time.values[part] != held else { return nil }
        if part == index { replaces = true }
        return time.record
    }
}

extension Access {
    func timeFields(_ e: Element) -> [Node] {
        let s = e.style, time = TimeParts(s.markers), pose = place(e), active = timeEntry?.element === e ? timeEntry?.index : nil
        func name(_ word: String) -> String { strings["VoiceOver.Common." + word] ?? word }
        let picker = Node(element: e, screen: screen, role: .group, frame: pose.bounds(CGRect(origin: .zero, size: e.frame.size)), label: s.accessibilityLabel.isEmpty ? name("Time") : s.accessibilityLabel,
                          value: time.digits.joined(separator: ":"), help: s.accessibilityHelp, enabled: !s.disabled, allowed: .reveal)
        let units = ["Hours", "Minutes", "Seconds"].map(name)
        return [picker] + TimeLayout(e, type).fields.enumerated().map { index, field in
            let value = time.values[index]
            return Node(element: e, screen: screen, part: UInt32(index + 1), role: .slider, frame: pose.bounds(field.frame), label: units[index], value: String(value), enabled: !s.disabled,
                        focused: index == active, range: (Double(value), 0, Double(TimeParts.limit(index))), allowed: s.disabled ? .reveal : [.focus, .adjust, .edit, .reveal])
        }
    }
}

extension Painter {
    func timePicker(_ e: Element, _ canvas: Canvas) {
        var c = canvas
        if e.style.disabled { c.alpha *= 0.5 }
        let layout = TimeLayout(e, type), active = timeEntry?.element === e ? timeEntry?.index : nil
        func draw(_ piece: TimeLayout.Piece, _ ink: String) {
            c.text(piece.block, x: Double(piece.frame.minX), y: Double(piece.frame.midY - piece.block.size.height / 2), width: Double(piece.frame.width), align: .center,
                   tint: palette.ink(nil, ink))
        }
        for (index, field) in layout.fields.enumerated() {
            if index == active { c.fill(field.frame, Radii(4), palette.ink(nil, "accent")) }
            draw(field, index == active ? "accentText" : "text")
        }
        for colon in layout.colons { draw(colon, "secondary") }
    }
}
