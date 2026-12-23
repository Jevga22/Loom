#if DEBUG || LOOM_TEST_CLOCK
@MainActor public final class LoomTestAnimationClock {
    private weak var view: LoomView?
    public let framesPerSecond: Int
    public private(set) var frame = 0
    public var time: Double { Double(frame) / Double(framesPerSecond) }

    public init?(view: LoomView, framesPerSecond: Int) {
        guard (1...240).contains(framesPerSecond), !view.committed else { return nil }
        self.view = view
        self.framesPerSecond = framesPerSecond
        let clock = view.frameClock ?? LoomFrameClock(view: view)
        guard !clock.manual else { return nil }
        view.frameClock = clock
        clock.useManualTime(period: 1 / Double(framesPerSecond))
        view.presentManualFrame(clock)
    }

    public func advance() {
        guard let view, let clock = view.frameClock else { return }
        view.flushManualFrame()
        frame += 1
        view.presentManualFrame(clock, at: 1 + time)
    }
}

extension LoomView {
    @MainActor func flushManualFrame() {
        updateNow()
        LoomLayerTransaction.flush()
    }

    @MainActor func presentManualFrame(_ clock: LoomFrameClock, at timestamp: TimeInterval? = nil) {
        LoomLayerTransaction.begin(animated: false)
        if let timestamp {
            layer?.holdAnimations(at: timestamp)
            clock.advanceManual(to: timestamp)
        } else {
            layer?.holdAnimations(at: clock.frameTarget)
        }
        LoomLayerTransaction.commit()
        flushManualFrame()
    }
}
#endif
