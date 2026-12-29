import CLoomBridge
import Foundation

public struct LoomGradientPlan: Equatable {
    public enum Kind: UInt8 {
        case axial, radial, conic
    }

    public let kind: Kind
    public let startPoint: CGPoint
    public let endPoint: CGPoint
    public let locations: [Double]?
    public let conicAngle: Double

    public init(_ record: LoomRecord, colorCount: Int) {
        if case let .list(stops)? = record["stops"] ?? record["locations"], stops.count == colorCount {
            let parsed = stops.compactMap(\.asFiniteDouble)
            locations = parsed.count == colorCount ? parsed : nil
        } else {
            locations = nil
        }
        func point(_ key: String) -> LoomVectorPoint {
            let p = Self.unitPoint(record[key])
            return LoomVectorPoint(x: Double(p?.x ?? .nan), y: Double(p?.y ?? .nan))
        }
        let type = record["type"]?.text ?? "", turn = record["startAngle"]
        let plan = loom_gradient_shape(type, type.utf8.count, point("start"), point("end"), point("center"),
                                       record["angle"]?.asCoordinate ?? 90, turn != nil, turn?.asDouble ?? 0)
        kind = Kind(rawValue: plan.kind) ?? .axial
        startPoint = CGPoint(x: plan.start.x, y: plan.start.y)
        endPoint = CGPoint(x: plan.end.x, y: plan.end.y)
        conicAngle = plan.angle
    }

    public static func unitPoint(_ value: Value?) -> CGPoint? {
        guard case let .list(xy)? = value, xy.count == 2,
              let x = xy[0].asDouble, let y = xy[1].asDouble,
              x.isFinite, y.isFinite, Float(x).isFinite, Float(y).isFinite else { return nil }
        return CGPoint(x: x, y: y)
    }

    public static func normalizedConicAngle(_ angle: Double) -> Double { loom_gradient_turn(angle) }

    public static func orderedStops<Color>(stops: [Double]?, colors: [Color]) -> (stops: [Double], colors: [Color]) {
        var resolved = colors.count == 1 ? [colors[0], colors[0]] : colors
        var places = stops ?? []
        if places.count != resolved.count { places = resolved.count > 1 ? resolved.indices.map { Double($0) / Double(resolved.count - 1) } : [] }
        if zip(places, places.dropFirst()).contains(where: { $0 > $1 }) {
            let order = places.indices.sorted { (places[$0], $0) < (places[$1], $1) }
            (places, resolved) = (order.map { places[$0] }, order.map { resolved[$0] })
        }
        return (places, resolved)
    }
}
