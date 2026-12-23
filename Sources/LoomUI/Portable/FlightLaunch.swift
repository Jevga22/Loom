import Foundation
import LoomCore

public struct LoomFlightDrop {
    public var scale: CGFloat
    public var duration: Double
    public var fadeDuration: Double
    public var spring: Bool

    public init(scale: CGFloat = 1, duration: Double = 0.15, fadeDuration: Double? = nil, spring: Bool = false) {
        self.scale = scale
        self.duration = max(0.01, duration)
        self.fadeDuration = max(0.01, fadeDuration ?? duration)
        self.spring = spring
    }

    public static let fade = LoomFlightDrop()

    public static func shrink(to scale: CGFloat, duration: Double, fadeDuration: Double) -> LoomFlightDrop {
        LoomFlightDrop(scale: scale, duration: duration, fadeDuration: fadeDuration, spring: true)
    }
}

extension LoomFlightDrop {
    struct Track: Equatable {
        let keyPath: String
        let to: CGFloat
        let curve: LoomCurve
    }

    var tracks: [Track] {
        let kind: LoomCurve.Kind = spring ? .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5) : .timing("easeInOut")
        let fade = Track(keyPath: "opacity", to: 0, curve: LoomCurve(kind: kind, duration: fadeDuration, delay: 0))
        return scale == 1 ? [fade] : [fade, Track(keyPath: "transform.scale", to: scale, curve: LoomCurve(kind: kind, duration: duration, delay: 0))]
    }

    var span: Double { max(duration, fadeDuration) }
}

public struct LoomFlightLaunch {
    public var id: String
    public var frame: CGRect
    public var cornerRadius: CGFloat
    public var snapshot: LoomPixelImage?
    public var snapshotFrame: CGRect?
    public var anchors: [String: CGPoint]
    public var parks: Bool
    public var timeout: Double
    public var drop: LoomFlightDrop
    public weak var conceals: LoomHostLayer?

    public init(id: String, frame: CGRect, cornerRadius: CGFloat = 0, snapshot: LoomPixelImage? = nil, snapshotFrame: CGRect? = nil,
                anchors: [String: CGPoint] = [:], parks: Bool = false, timeout: Double = 1, drop: LoomFlightDrop = .fade, conceals: LoomHostLayer? = nil) {
        self.id = id
        self.frame = frame
        self.cornerRadius = cornerRadius
        self.snapshot = snapshot
        self.snapshotFrame = snapshotFrame
        self.anchors = anchors
        self.parks = parks
        self.timeout = timeout
        self.drop = drop
        self.conceals = conceals
    }

    static func source(of id: String, in root: Element) -> Element? {
        if root.style.flightSource == id { return root }
        var source: Element?
        root.forEachDescendant { e in
            if source == nil, e.style.flightSource == id, e.rendered { source = e }
        }
        return source
    }
}

struct LoomFlightTarget {
    let hold: Double
    let standsIn: Bool
    private let inset: CGRect?

    init(_ value: Value) {
        guard case let .record(fields) = value else {
            hold = 0.5
            standsIn = false
            inset = nil
            return
        }
        hold = fields["hold"]?.asDouble.flatMap { $0.isFinite ? min(5, max(0, $0)) : nil } ?? 0.5
        standsIn = fields["standIn"]?.isTruthy == true
        let sides = fields["content"]?.asList?.map { CGFloat($0.asDouble ?? .nan) } ?? []
        inset = sides.count == 4 && sides.allSatisfy(\.isFinite) && sides[2] > 0 && sides[3] > 0
            ? CGRect(x: sides[0], y: sides[1], width: sides[2], height: sides[3]) : nil
    }

    func content(in frame: CGRect) -> CGRect {
        inset?.offsetBy(dx: frame.minX, dy: frame.minY) ?? frame
    }
}

struct LoomFlightArrival {
    struct Spot {
        let element: Element
        let frame: CGRect
        let target: LoomFlightTarget
        let content: CGRect

        init(element: Element, frame: CGRect) {
            self.element = element
            self.frame = frame
            target = LoomFlightTarget(element.style.flightTarget)
            content = target.content(in: frame)
        }
    }

    let spots: [Spot]
    let source: CGRect
    let snapshot: CGRect
    let anchors: [String: CGPoint]
    let since: TimeInterval
    let union: CGRect

    init(spots: [Spot], source: CGRect, snapshot: CGRect, anchors: [String: CGPoint], since: TimeInterval) {
        self.spots = spots
        self.source = source
        self.snapshot = snapshot
        self.anchors = anchors
        self.since = since
        union = spots.reduce(CGRect.null) { $0.union($1.content) }
    }

    static func spots(for record: LoomFlightRecord, in root: Element, visible: CGRect, frame: (Element) -> CGRect) -> [Spot] {
        var spots: [Spot] = []
        root.forEachDescendant { e in
            guard e.style.flightTargetId == record.launch.id, e.rendered, e.renderObject != nil, !record.isKnown(e) else { return }
            spots.append(Spot(element: e, frame: frame(e)))
        }
        return spots.allSatisfy { $0.frame.width > 0 && $0.frame.height > 0 && visible.contains($0.frame.insetBy(dx: 1, dy: 1)) } ? spots : []
    }

    func landing(at index: Int, of record: LoomFlightRecord) -> LoomRecord {
        let spot = spots[index]
        let origin = spot.frame.origin
        func point(_ x: CGFloat, _ y: CGFloat) -> [String: Value] {
            ["x": .double(Double(x - origin.x)), "y": .double(Double(y - origin.y))]
        }
        func rect(_ rect: CGRect) -> [String: Value] {
            point(rect.minX, rect.minY).merging(["w": .double(Double(rect.width)), "h": .double(Double(rect.height))]) { $1 }
        }
        var fields = rect(source)
        fields["since"] = .double(since)
        fields["r"] = .double(Double(record.launch.cornerRadius))
        fields["tw"] = .double(Double(spot.frame.width))
        fields["th"] = .double(Double(spot.frame.height))
        fields["anchors"] = .record(LoomRecord(anchors.mapValues { .record(LoomRecord(point($0.x, $0.y))) }))
        fields["ghost"] = record.launch.snapshot == nil ? .null : .string(record.ghost)
        fields["snapshot"] = .record(LoomRecord(rect(snapshot)))
        fields["content"] = .record(LoomRecord(rect(spot.content)))
        fields["union"] = .record(LoomRecord(rect(union)))
        fields["count"] = .int(spots.count)
        fields["index"] = .int(index)
        fields["id"] = .string(record.launch.id)
        return LoomRecord(fields)
    }

    func crop(_ frame: CGRect) -> CGRect? {
        guard union.width > 0, union.height > 0 else { return nil }
        let shown = frame.intersection(union)
        guard !shown.isEmpty else { return nil }
        return CGRect(x: (shown.minX - union.minX) / union.width, y: (shown.minY - union.minY) / union.height,
                      width: shown.width / union.width, height: shown.height / union.height)
    }
}

extension Element {
    var flightHandler: (element: Element, action: Int32)? {
        var holder: Element? = self
        while let current = holder {
            if let action = current.style.onFlight { return (current, action) }
            holder = current.parent
        }
        return nil
    }
}
