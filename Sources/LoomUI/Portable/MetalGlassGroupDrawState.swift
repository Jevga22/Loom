struct MetalGlassGroupDrawState {
    enum Step: Equatable {
        case reuse
        case wait
        case draw
    }

    private static let maximumInFlight = 2

    var dirty = true
    private(set) var draws = 0
    private(set) var inFlight = 0
    private(set) var lastActive = false
    private var signature: Int?

    mutating func step(signature: Int, still: Bool, active: Bool, hasOutput: @autoclosure () -> Bool, outputIsSurface: @autoclosure () -> Bool) -> Step {
        lastActive = active || inFlight > 0
        if !dirty, !active, signature == self.signature, hasOutput(), !still || !outputIsSurface() { return .reuse }
        if !still, inFlight >= Self.maximumInFlight {
            dirty = true
            return .wait
        }
        return .draw
    }

    mutating func begin(signature: Int) {
        self.signature = signature
        dirty = false
    }

    mutating func submit() { inFlight += 1 }
    mutating func complete() { inFlight -= 1 }
    mutating func finish() { draws += 1 }

    mutating func invalidate() {
        signature = nil
        dirty = true
    }

    mutating func rejectSubmission() {
        complete()
        invalidate()
    }
}
