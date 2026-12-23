import Foundation
import LoomCore

extension Screen {
    private static let tapAdvice = LoomElementReach.Advice(outside: "scroll to it with --scroll or choose a larger --size", clipped: "scroll to it with --scroll")

    func tapPoint(_ id: String) throws -> CGPoint {
        var found: Element? = runtime.root.style.id == id ? runtime.root : nil
        runtime.root.forEachDescendant { if found == nil, $0.style.id == id { found = $0 } }
        guard let found else { throw Failure("cannot tap #\(id): no element has this id") }
        let reach = LoomElementReach(found, in: CGRect(origin: .zero, size: size)) { self.window($0).bounds(CGRect(origin: .zero, size: $0.frame.size)) }
        if let problem = reach.tapProblem(Self.tapAdvice, responds: Self.interactive) { throw Failure("cannot tap #\(id): \(problem)") }
        let shown = reach.visibleFrame
        return CGPoint(x: shown.midX, y: shown.midY)
    }
}
