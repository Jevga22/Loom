import Foundation
import LoomCore

struct LoomStepOption: Equatable {
    let title: String
    let image: String
    let label: String

    static func read(_ steps: Value) -> (options: [LoomStepOption], titled: Bool) {
        var titled = false
        let options: [LoomStepOption] = (steps.asList ?? []).map { step in
            if case let .record(fields) = step {
                if fields["title"] != nil { titled = true }
                let title = fields["title"]?.text ?? ""
                return LoomStepOption(title: title, image: fields["image"]?.text ?? "", label: fields["label"]?.text ?? title)
            }
            titled = true
            return LoomStepOption(title: step.text, image: "", label: step.text)
        }
        return (options, titled)
    }

    static func markers(_ value: Value) -> [CGFloat] {
        guard let list = value.asList, list.count == 2, let low = list[0].asDouble, let high = list[1].asDouble else { return [] }
        return [CGFloat(low), CGFloat(high)]
    }
}

struct LoomStepSliderGeometry: Equatable {
    static let thumbSize = CGSize(width: 32, height: 20)
    static let liftedThumbSize = CGSize(width: 46, height: 28)
    static let square: CGFloat = 10
    static let dot: CGFloat = 4

    let size: CGSize
    let count: Int
    let leading: CGFloat
    let trailing: CGFloat
    let top: CGFloat
    let shift: CGFloat
    let markerWidths: [CGFloat]
    let minX: CGFloat
    let lineWidth: CGFloat
    let per: CGFloat

    init(size: CGSize, count: Int, insets: Insets, titled: Bool, markerWidths: [CGFloat], scale: CGFloat) {
        self.size = size
        self.count = count
        leading = insets.leading
        trailing = insets.trailing
        top = insets.top
        shift = titled ? 24 - insets.bottom : 0
        self.markerWidths = markerWidths
        let minWidth = markerWidths.first ?? 0
        let maxWidth = markerWidths.count > 1 ? markerWidths[1] : 0
        let gap: CGFloat = markerWidths.isEmpty ? 0 : 20
        lineWidth = size.width - (insets.leading + minWidth) - (insets.trailing + maxWidth) - gap * 2
        minX = insets.leading + minWidth + gap
        let s = max(1, scale)
        per = (lineWidth / CGFloat(max(1, count - 1)) * s).rounded(.down) / s
    }

    func focusX(_ width: CGFloat) -> CGFloat { ((size.width - width) / 2).rounded() }
    func focusY(_ height: CGFloat) -> CGFloat { ((size.height - height) / 2).rounded() + shift }

    var lineY: CGFloat { focusY(2) }
    var lineEnd: CGFloat { focusX(lineWidth) + lineWidth }
    var squareY: CGFloat { focusY(Self.square) }
    var thumbCenterY: CGFloat { focusY(Self.thumbSize.height) + Self.thumbSize.height / 2 }

    func center(_ index: Int) -> CGFloat { minX + per * CGFloat(index) }

    static func index(of value: Double, count: Int) -> Int {
        guard value.isFinite, count > 0 else { return 0 }
        return Int(min(max(value.rounded(), 0), Double(count - 1)))
    }

    func centerX(at position: CGFloat) -> CGFloat {
        guard count > 0 else { return minX }
        let clamped = min(max(position, 0), CGFloat(count - 1))
        let lower = Int(clamped.rounded(.down))
        let upper = min(lower + 1, count - 1)
        return center(lower) + (center(upper) - center(lower)) * (clamped - CGFloat(lower))
    }

    static func isPassed(_ index: Int, at position: CGFloat) -> Bool { CGFloat(index) <= position + 0.001 }

    func remainder(after position: CGFloat) -> CGFloat { max(0, lineEnd - (minX + per * position)) }

    func position(atX x: CGFloat) -> CGFloat {
        guard count > 1 else { return 0 }
        let step = max(1, per)
        return min(max((x - minX) / step, 0), CGFloat(count - 1))
    }

    var lineRect: CGRect { CGRect(x: minX, y: lineY, width: max(0, lineWidth), height: 2) }

    func squareRect(_ index: Int) -> CGRect {
        CGRect(x: center(index) - (index > 0 ? Self.square / 2 : 0), y: squareY, width: Self.square, height: Self.square)
    }

    func dotRect(_ index: Int) -> CGRect {
        let inset = (Self.square - Self.dot) / 2
        return squareRect(index).insetBy(dx: inset, dy: inset)
    }

    func markerRect(_ index: Int, size marker: CGSize) -> CGRect {
        CGRect(x: index == 0 ? leading : size.width - trailing - marker.width, y: focusY(marker.height), width: marker.width, height: marker.height)
    }

    func captionRect(size caption: CGSize) -> CGRect {
        CGRect(x: focusX(caption.width), y: top, width: caption.width, height: caption.height)
    }

    func titleRects(_ index: Int, title: CGSize, image: CGSize?) -> (title: CGRect, image: CGRect?) {
        let square = squareRect(index)
        var x = min(max(square.minX - title.width / 2 + 4, minX), size.width - title.width - minX)
        if index == count - 1 { x = min(x, square.minX + 5 - title.width) }
        let y = square.minY - 15 - title.height
        let icon = image.map { CGRect(x: x - $0.width + 4, y: y, width: $0.width, height: $0.height) }
        return (CGRect(x: icon == nil ? x : x + 6, y: y, width: title.width, height: title.height), icon)
    }

    func thumbRect(at position: CGFloat) -> CGRect {
        let s = Self.thumbSize
        return CGRect(x: centerX(at: position) - s.width / 2, y: thumbCenterY - s.height / 2, width: s.width, height: s.height)
    }

    func liftedRect(around rest: CGRect) -> CGRect {
        let s = Self.liftedThumbSize
        return CGRect(x: rest.midX - s.width / 2, y: rest.midY - s.height / 2, width: s.width, height: s.height)
    }

    var pressArea: CGRect {
        guard count > 0 else { return .null }
        let first = center(0), last = center(count - 1)
        return CGRect(x: first - 20, y: thumbCenterY - 16, width: last - first + 40, height: 32)
    }

    var stepRects: [CGRect] {
        let y = focusY(20)
        return (0..<count).map { CGRect(x: center($0) - 10, y: y, width: 20, height: 20) }
    }
}
