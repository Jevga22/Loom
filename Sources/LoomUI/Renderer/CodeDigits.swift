import Foundation
import LoomCore

final class CodeDigits {
    private var link: ElementLink
    private var cells = LoomCodeDigitCells()
    var entry = LoomCodeEntry()

    init(_ e: Element) { link = e.link }

    func follow(_ e: Element, text: String, caret: Int?) {
        if link !== e.link {
            link = e.link
            cells.reset()
            entry = LoomCodeEntry()
        }
        entry.resize(to: Field.limit(e))
        entry.show(text)
        entry.focused = caret.map(entry.cell)
    }

    func show(at time: Double) { cells.show(entry, at: time) }

    func digits(in cell: Int, at time: Double) -> [LoomCodeDigitCells.Digit] { cells.digits(in: cell, at: time) }

    func isMoving(at time: Double) -> Bool { cells.isMoving(at: time) }
}

extension Access {
    func codeCells(_ e: Element) -> [Node] {
        let s = e.style, entry = screen.painter.digits(e).entry, count = entry.digits.count, pose = place(e), names = LoomCodeFieldNames(localized: screen.localized)
        let cells = LoomCodeCells(count: count, in: e.frame.size)
        let group = Node(element: e, screen: screen, role: .group, frame: pose.bounds(CGRect(origin: .zero, size: e.frame.size)), label: s.accessibilityLabel,
                         value: entry.code, help: s.accessibilityHelp, enabled: !s.disabled, allowed: .reveal)
        return [group] + (0..<count).map { index in
            Node(element: e, screen: screen, part: UInt32(index + 1), role: .field, frame: pose.bounds(cells.frame(index)), label: names.cell(index, of: count),
                 value: entry.text(at: index), enabled: !s.disabled, focused: index == entry.focused, allowed: s.disabled ? .reveal : [.focus, .reveal])
        }
    }
}

extension Painter {
    func digits(_ e: Element) -> CodeDigits {
        let digits = look(e).digits ?? CodeDigits(e), edit = field?.element === e ? field?.edit : nil
        digits.follow(e, text: edit?.text ?? texts.text(e), caret: edit?.selection.lowerBound)
        return digits
    }

    func code(_ e: Element, _ canvas: Canvas) {
        let digits = digits(e), outlined = digits.entry.outlined(isFocused: field?.element === e, locked: e.style.disabled)
        let cells = LoomCodeCells(count: digits.entry.digits.count, in: e.frame.size)
        digits.show(at: time)
        if digits.isMoving(at: time) { again(1.0 / 60) }
        let face = Face(family: Palette.monospaced, size: 24, weight: Palette.weight("medium"))
        let ink = palette.ink(.token(e.style.disabled ? "secondary" : "text"), "text")
        var corners = Radii(10)
        corners.isSmooth = true
        for index in 0..<cells.count {
            let c = shaken(e, cell: index, canvas), cell = cells.frame(index)
            c.fill(cell, corners, palette.ink(.token("surface"), "surface"), border: index == outlined ? 1 : 0, borderInk: palette.ink(.token("accent"), "accent"))
            for digit in digits.digits(in: index, at: time) where digit.pose.opacity > 0 {
                let block = type.line(String(digit.text), face, ink), pose = digit.pose
                let frame = LoomCodeDigitMotion(size: block.size, scale: scale).frame.offsetBy(dx: cell.minX, dy: cell.minY)
                var c = c
                c.alpha *= pose.opacity
                c.t = Affine.translation(Double(-frame.midX), Double(-frame.midY)).then(.scale(pose.scale, pose.scale))
                    .then(.translation(Double(frame.midX), Double(frame.midY) + pose.rise)).then(c.t)
                c.text(block, x: Double(frame.minX), y: Double(frame.minY), width: Double(frame.width), align: .start)
            }
        }
    }
}
