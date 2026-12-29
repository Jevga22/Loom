struct ScrollRouter<ID: Equatable> {
    let gestureTimeout = 0.25
    private(set) var lastEventTime: Double?

    mutating func reset() { lastEventTime = nil }
    mutating func claim(at time: Double) { lastEventTime = time }
    func isLocked(at time: Double) -> Bool {
        time.isFinite && lastEventTime.map { time >= $0 && time - $0 <= gestureTimeout } == true
    }
}
