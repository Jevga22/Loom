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
        let start = Self.unitPoint(record["start"]), end = Self.unitPoint(record["end"])
        switch record["type"]?.text {
        case "radial":
            (kind, startPoint, endPoint, conicAngle) = (.radial, start ?? CGPoint(x: 0.5, y: 0.5), end ?? CGPoint(x: 1, y: 1), 0)
        case "conic":
            let c = Self.unitPoint(record["center"]) ?? start ?? CGPoint(x: 0.5, y: 0.5), turn = record["startAngle"], raw = turn?.asDouble ?? 0
            let a = turn == nil && end != nil ? atan2(end!.y - c.y, end!.x - c.x) : raw.isFinite && raw.truncatingRemainder(dividingBy: 2 * .pi) != 0 ? atan2(sin(raw), cos(raw)) : 0
            let p = (turn == nil ? end : nil) ?? CGPoint(x: c.x + cos(a) / 2, y: c.y + sin(a) / 2)
            (kind, startPoint, endPoint, conicAngle) = (.conic, c, p, a)
        default:
            let r = (record["angle"]?.asCoordinate ?? 90) * (.pi / 180), dx = cos(r) / 2, dy = sin(r) / 2
            let pair = start.flatMap { s in end.map { (s, $0) } } ?? (CGPoint(x: 0.5 - dx, y: 0.5 - dy), CGPoint(x: 0.5 + dx, y: 0.5 + dy))
            (kind, startPoint, endPoint, conicAngle) = (.axial, pair.0, pair.1, 0)
        }
    }

    public static func unitPoint(_ value: Value?) -> CGPoint? {
        guard case let .list(xy)? = value, xy.count == 2,
              let x = xy[0].asDouble, let y = xy[1].asDouble,
              x.isFinite, y.isFinite, Float(x).isFinite, Float(y).isFinite else { return nil }
        return CGPoint(x: x, y: y)
    }
}
