import Foundation

struct LoomTabGroupLayout {
    static let innerInset: CGFloat = 4

    let itemFrames: [CGRect]
    let rightToLeft: Bool
    private let leadingFrames: [CGRect]
    private let width: CGFloat

    init(size: CGSize, count: Int, scale: CGFloat, rightToLeft: Bool = false) {
        let inner = max(0, size.width - Self.innerInset * 2)
        let frames = (0 ..< max(0, count)).map { index in
            let left = Self.floorPixels(Self.innerInset + inner * CGFloat(index) / CGFloat(count), scale: scale)
            let right = Self.floorPixels(Self.innerInset + inner * CGFloat(index + 1) / CGFloat(count), scale: scale)
            return CGRect(x: left, y: Self.innerInset, width: right - left, height: max(0, size.height - Self.innerInset * 2))
        }
        leadingFrames = frames
        width = size.width
        self.rightToLeft = rightToLeft
        itemFrames = rightToLeft ? frames.map { CGRect(x: size.width - $0.maxX, y: $0.minY, width: $0.width, height: $0.height) } : frames
    }

    var forward: CGFloat { rightToLeft ? -1 : 1 }

    func index(at point: CGPoint) -> Int? {
        itemFrames.indices.min(by: { abs(itemFrames[$0].midX - point.x) < abs(itemFrames[$1].midX - point.x) })
    }

    func position(at x: CGFloat) -> CGFloat {
        let x = rightToLeft ? width - x : x
        for index in 0 ..< max(0, leadingFrames.count - 1) where x < leadingFrames[index + 1].midX {
            let distance = leadingFrames[index + 1].midX - leadingFrames[index].midX
            return CGFloat(index) + min(1, max(0, (x - leadingFrames[index].midX) / max(1, distance)))
        }
        return CGFloat(max(0, leadingFrames.count - 1))
    }

    func selectionFrame(at position: CGFloat, lifted: Bool, nativeLens: Bool) -> CGRect {
        guard !itemFrames.isEmpty else { return .zero }
        let position = min(CGFloat(itemFrames.count - 1), max(0, position))
        let lower = Int(position.rounded(.down))
        let upper = min(lower + 1, itemFrames.count - 1)
        let progress = position - CGFloat(lower)
        let first = itemFrames[lower]
        let second = itemFrames[upper]
        let frame = CGRect(x: first.minX + (second.minX - first.minX) * progress, y: first.minY, width: first.width + (second.width - first.width) * progress, height: first.height)
        return lifted ? frame.insetBy(dx: nativeLens ? -10 : -8, dy: -8) : frame
    }

    private static func floorPixels(_ value: CGFloat, scale: CGFloat) -> CGFloat {
        let scale = max(1, scale)
        return (value * scale).rounded(.down) / scale
    }
}

struct LoomTabGroupGesture {
    static let holdDuration: TimeInterval = 0.25
    static let dragDistance: CGFloat = 3
    static let reorderSlack: CGFloat = 4

    struct Drag: Equatable {
        let started: Bool
        let changed: Bool
    }

    let start: CGPoint
    let center: CGFloat
    let sourceIndex: Int
    let pressedAt: TimeInterval
    let heldPosition: CGFloat?
    private(set) var reordersTabs = false
    private(set) var position: CGFloat
    private(set) var destination: Int
    private(set) var isDragging = false

    init(start: CGPoint, center: CGFloat, sourceIndex: Int, pressedAt: TimeInterval, heldPosition: CGFloat?) {
        self.start = start
        self.center = center
        self.sourceIndex = sourceIndex
        self.pressedAt = pressedAt
        self.heldPosition = heldPosition
        position = CGFloat(sourceIndex)
        destination = sourceIndex
    }

    mutating func drag(to point: CGPoint, timestamp: TimeInterval, layout: LoomTabGroupLayout, canReorder: Bool) -> Drag? {
        let delta = point.x - start.x
        guard isDragging || abs(delta) >= Self.dragDistance else { return nil }
        let started = !isDragging
        if started { reordersTabs = canReorder && timestamp > pressedAt + Self.holdDuration }
        let x = center + delta
        let next = layout.position(at: x)
        if reordersTabs {
            let direction: CGFloat = next >= CGFloat(destination) ? 1 : -1
            let target = Int(layout.position(at: x - direction * layout.forward * Self.reorderSlack).rounded())
            if CGFloat(target - destination) * direction > 0 { destination = target }
        }
        let changed = position != next
        position = next
        isDragging = true
        return Drag(started: started, changed: changed)
    }

    func nearestIndex(count: Int) -> Int { max(0, min(count - 1, Int(position.rounded()))) }

    func slot(of index: Int) -> Int {
        guard reordersTabs, isDragging, index != sourceIndex else { return index }
        if sourceIndex < index && index <= destination { return index - 1 }
        if destination <= index && index < sourceIndex { return index + 1 }
        return index
    }

    func followedPosition(of index: Int) -> CGFloat? {
        guard index == sourceIndex else { return nil }
        return reordersTabs && isDragging ? position : heldPosition
    }

    func indexAfterReorder(of index: Int, count: Int) -> Int {
        var order = Array(0 ..< count)
        order.insert(order.remove(at: sourceIndex), at: destination)
        return order.firstIndex(of: index) ?? index
    }
}
