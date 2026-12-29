extension LoomScalarTrack {
    public var isValid: Bool {
        guard duration.isFinite, duration > 0 else { return false }
        switch values {
        case let .tween(from, to):
            return from.isFinite && to.isFinite
        case let .keyframes(keys):
            guard keys.first?.at == 0, keys.last?.at == 1 else { return false }
            var previous = -1.0
            for key in keys {
                guard key.at > previous, key.value.isFinite else { return false }
                previous = key.at
            }
            return true
        }
    }
}
