import Foundation
import LoomCore

struct StepOption {
    let title: String
    let image: String
    let label: String

    static func read(_ value: Value) -> [StepOption] {
        (value.asList ?? []).map { step in
            guard let fields = step.fields else { return StepOption(title: step.text, image: "", label: step.text) }
            let title = fields["title"]?.text ?? ""
            return StepOption(title: title, image: fields["image"]?.text ?? "", label: fields["label"]?.text ?? title)
        }
    }

    static func index(_ value: Double, of count: Int) -> Int {
        guard value.isFinite else { return 0 }
        return Int(max(0, min(value.rounded(), Double(count - 1))))
    }
}

struct StepChoice {
    static let hold = 1.0

    let element: Element
    var position: CGFloat
    var reported: Int
    var host: Int
    var until: Double?

    func holds(at time: Double) -> Bool {
        let s = element.style
        guard let until, time < until, !s.disabled, reported < s.stepCount else { return false }
        return StepOption.index(s.value, of: s.stepCount) != reported
    }
}

struct StepTrack {
    static let dot: CGFloat = 4

    let size: CGSize
    let inset: Insets
    let count: Int
    let line: CGRect
    let spacing: CGFloat

    init(size: CGSize, inset: Insets, count: Int, titled: Bool, markers: [CGFloat], scale: CGFloat) {
        self.size = size
        self.inset = inset
        self.count = count
        let gap: CGFloat = markers.isEmpty ? 0 : 20
        let left = inset.leading + (markers.first ?? 0) + gap, right = inset.trailing + (markers.last ?? 0) + gap
        let middle = (size.height / 2).rounded() + (titled ? 24 - inset.bottom : 0)
        line = CGRect(x: left, y: middle - 1, width: max(0, size.width - left - right), height: 2)
        let even = line.width / CGFloat(max(1, count - 1)), pixels = max(1, scale)
        spacing = even < Self.dot ? even : (even * pixels).rounded(.down) / pixels
    }

    var marks: Range<Int> { 0..<(spacing < Self.dot ? 0 : count) }

    var titleStride: Int { spacing < Self.dot ? Int(min(CGFloat(count), (Self.dot / spacing).rounded(.up))) : 1 }

    var pressArea: CGRect {
        guard count > 0 else { return .null }
        return CGRect(x: line.minX - 20, y: line.midY - 16, width: spacing * CGFloat(count - 1) + 40, height: 32)
    }

    func mark(_ step: Int) -> CGRect { CGRect(x: x(step) - (step > 0 ? 5 : 0), y: line.midY - 5, width: 10, height: 10) }

    func knob(_ position: CGFloat) -> CGRect { CGRect(x: line.minX + spacing * position - 16, y: line.midY - 10, width: Painter.stepThumb.width, height: Painter.stepThumb.height) }

    func position(at x: CGFloat) -> CGFloat {
        guard spacing > 0 else { return 0 }
        return max(0, min((x - line.minX) / spacing, CGFloat(count - 1)))
    }

    func title(_ step: Int, _ text: CGSize) -> CGRect {
        guard count > 1 else { return CGRect(origin: CGPoint(x: ((size.width - text.width) / 2).rounded(), y: inset.top), size: text) }
        let mark = mark(step), edge = step == count - 1 ? min(line.maxX, mark.midX) : line.maxX
        return CGRect(origin: CGPoint(x: min(max(mark.midX - 1 - text.width / 2, line.minX), edge - text.width), y: mark.minY - 15 - text.height), size: text)
    }

    func marker(trailing: Bool, _ text: CGSize) -> CGRect {
        CGRect(origin: CGPoint(x: trailing ? size.width - inset.trailing - text.width : inset.leading, y: line.midY - (text.height / 2).rounded(.down)), size: text)
    }

    private func x(_ step: Int) -> CGFloat { line.minX + spacing * CGFloat(step) }
}

extension Painter {
    private func markers(_ e: Element) -> [TextBlock] {
        let sizes = e.style.markers.asList ?? [], numbers = sizes.compactMap(\.asDouble)
        guard sizes.count == 2, numbers.count == 2 else { return [] }
        return numbers.map { type.line("A", palette.face(FontSpec(size: CGFloat($0))), Ink(0, 0, 0)) }
    }

    private func track(_ e: Element, _ markers: [TextBlock]) -> StepTrack {
        let s = e.style
        return StepTrack(size: e.frame.size, inset: s.logicalPadding, count: s.stepCount, titled: s.stepsTitled, markers: markers.map(\.size.width), scale: CGFloat(scale))
    }

    func track(_ e: Element) -> StepTrack { track(e, markers(e)) }

    func steps(_ e: Element, _ canvas: Canvas) {
        let s = e.style, markers = markers(e), track = track(e, markers)
        guard track.count > 0 else { return }
        let width = e.frame.width, mirrored = s.flipsForRightToLeft
        var c = canvas
        if mirrored { c.t = Affine.scale(-1, 1).then(.translation(Double(width), 0)).then(canvas.t) }
        func place(_ r: CGRect) -> CGRect { mirrored ? CGRect(x: width - r.maxX, y: r.minY, width: r.width, height: r.height) : r }
        func write(_ block: TextBlock, _ frame: CGRect, _ ink: Ink) {
            let r = place(frame)
            c.text(block, x: Double(r.minX), y: Double(r.minY), width: Double(r.width), align: .start, tint: ink)
        }
        let choice = stepChoice.flatMap { $0.element === e ? $0 : nil }
        if let until = choice?.until { again(max(0, until - time)) }
        let position = min(choice?.position ?? CGFloat(StepOption.index(s.value, of: s.stepCount)), CGFloat(track.count - 1))
        let knob = track.knob(position), line = track.line, marks = track.marks
        let on = palette.ink(s.tint, "accent"), off = palette.ink(s.offTint, "secondary"), card = palette.ink(.token("card"), "card")
        c.fill(place(CGRect(x: line.minX, y: line.minY, width: knob.midX - line.minX, height: line.height)), on)
        c.fill(place(CGRect(x: knob.midX, y: line.minY, width: line.maxX - knob.midX, height: line.height)), off)
        for step in marks { c.fill(place(track.mark(step)), card) }
        for step in marks {
            let mark = track.mark(step), side = StepTrack.dot
            c.fill(place(CGRect(x: mark.midX - side / 2, y: mark.midY - side / 2, width: side, height: side)), Radii(Double(side) / 2), CGFloat(step) <= position + 0.001 ? on : off)
        }
        let text = palette.ink(.token("text"), "text")
        for (block, trailing) in zip(markers, [false, true]) { write(block, track.marker(trailing: trailing, block.size), text) }
        if s.stepsTitled, track.spacing > 0 {
            let face = palette.face(FontSpec(size: 12)), secondary = palette.ink(.token("secondary"), "secondary")
            var next = 0
            for (step, option) in StepOption.read(s.steps).enumerated() where !option.title.isEmpty || !option.image.isEmpty {
                guard step >= next || step == track.count - 1 else { continue }
                next = step + track.titleStride
                let block = type.line(option.title, face, Ink(0, 0, 0))
                var frame = track.title(step, block.size)
                if track.count > 1, !option.image.isEmpty {
                    if let size = images.size(option.image) {
                        image(e, self.face(e, option.image), c, place(CGRect(origin: CGPoint(x: frame.minX + 4 - size.width, y: frame.minY), size: size)), Radii())
                    }
                    frame.origin.x += 6
                }
                write(block, frame, secondary)
            }
        }
        if drawGlassStep(e, c, place(knob)) { return }
        c.fill(place(knob), Radii(10), Ink(1, 1, 1), border: 0.5, borderInk: palette.ink(.token("separator"), "separator"))
    }
}
