import Foundation

final class FrameRelay3D<Frame> {
    enum Take {
        case ready(Frame)
        case fetching
        case none
    }

    private let condition = NSCondition()
    private var ready: Frame?
    private var fetching = false
    private var generation = 0
    private let queue = DispatchQueue(label: "loom.3d.drawables", qos: .userInteractive)

    var holdsDrawable: Bool {
        condition.lock()
        defer { condition.unlock() }
        return ready != nil
    }

    func take(patience: TimeInterval, where fits: (Frame) -> Bool) -> Take {
        condition.lock()
        if fetching, ready == nil, patience > 0 {
            let deadline = Date(timeIntervalSinceNow: patience)
            while fetching, ready == nil, condition.wait(until: deadline) {}
        }
        let frame = ready
        ready = nil
        let busy = fetching
        condition.unlock()
        if let frame, fits(frame) { return .ready(frame) }
        return busy ? .fetching : .none
    }

    func prefetch(_ next: @escaping () -> Frame?) {
        condition.lock()
        guard !fetching, ready == nil else { condition.unlock(); return }
        fetching = true
        let issued = generation
        condition.unlock()
        queue.async { [weak self] in
            let frame = next()
            guard let self else { return }
            self.condition.lock()
            self.fetching = false
            if issued == self.generation { self.ready = frame }
            self.condition.broadcast()
            self.condition.unlock()
        }
    }

    func reset() {
        condition.lock()
        ready = nil
        generation += 1
        condition.unlock()
    }
}
