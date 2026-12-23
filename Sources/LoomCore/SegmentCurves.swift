package struct LoomSegmentCurves<Curve> {
    private let shared: [Curve]
    private let overrides: [String: LoomTiming]
    private let convert: (LoomTiming) -> Curve

    package init(_ frames: LoomKeyframes, convert: @escaping (LoomTiming) -> Curve) {
        self.convert = convert
        let source = LoomSegmentCurves<LoomTiming>(frames)
        shared = source.shared.map(convert)
        overrides = source.overrides
    }

    init(_ frames: LoomKeyframes) where Curve == LoomTiming {
        convert = { $0 }
        shared = frames.curves.flatMap { $0.isEmpty ? nil : $0 } ?? [frames.timing]
        overrides = frames.trackCurves
    }

    package func selected(for track: String?) -> [Curve] {
        if let track, let own = overrides[track] { return [convert(own)] }
        return shared
    }

    package func expanded(for track: String?, values: Int) -> [Curve] {
        let count = max(1, values - 1)
        let curves = selected(for: track)
        if curves.count == count { return curves }
        if curves.count == 1 { return Array(repeating: curves[0], count: count) }
        return (0..<count).map { curves[min($0, curves.count - 1)] }
    }
}
