public struct StrokeTrim: Equatable {
    public let start: Double
    public let end: Double

    public static func keyframe(_ track: String, _ value: Double) -> Double {
        track == "lineDashPhase" ? value : track == "lineWidth" ? max(0, value) : min(1, max(0, value))
    }

    public init(start: Double, end: Double) {
        self.start = max(0, min(1, start))
        self.end = max(0, min(1, end))
    }

    public init(_ stroke: Value) {
        if case let .record(fields) = stroke {
            self.init(start: fields["start"]?.asDouble ?? 0, end: fields["end"]?.asDouble ?? fields["value"]?.asDouble ?? 1)
        } else {
            self.init(start: 0, end: stroke.asDouble ?? 1)
        }
    }
}
