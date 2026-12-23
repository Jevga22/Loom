import Foundation

public protocol LoomAudioScheduling: AnyObject {
    func schedule(after seconds: Double, _ work: @escaping () -> Void) -> () -> Void
    func schedule(every seconds: Double, _ work: @escaping () -> Void) -> () -> Void
    func main(_ work: @escaping () -> Void)
}

public enum LoomAudioTimers {
    public static var shared: LoomAudioScheduling = LoomAudioDispatchTimers()
}

final class LoomAudioDispatchTimers: LoomAudioScheduling {
    func schedule(after seconds: Double, _ work: @escaping () -> Void) -> () -> Void {
        start(seconds, repeating: .infinity, work)
    }

    func schedule(every seconds: Double, _ work: @escaping () -> Void) -> () -> Void {
        start(seconds, repeating: seconds, work)
    }

    func main(_ work: @escaping () -> Void) { DispatchQueue.main.async(execute: work) }

    private func start(_ delay: Double, repeating interval: Double, _ work: @escaping () -> Void) -> () -> Void {
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now() + delay, repeating: interval, leeway: .milliseconds(interval >= 0.25 && interval.isFinite ? 50 : 0))
        timer.setEventHandler(handler: work)
        timer.resume()
        return { timer.cancel() }
    }
}
