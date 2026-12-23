import Foundation
import LoomCore

struct LoomSegmentsPillMotion: Equatable {
    struct Place: Equatable {
        var origin: CGPoint
        var size: CGSize
    }

    enum Resize: Equatable {
        case bounds(from: CGSize)
        case height(from: CGFloat)
    }

    let target: Place
    let transition: LoomSegmentsTransition
    private(set) var stops = false
    private(set) var movesFrom: CGPoint?
    private(set) var resize: Resize?

    init(to frame: CGRect, model: Place, shown: Place, transition: LoomSegmentsTransition) {
        target = Place(origin: frame.origin, size: frame.size)
        self.transition = transition
        guard transition != .immediate else {
            stops = model != target
            return
        }
        if shown.origin != target.origin { movesFrom = shown.origin }
        guard shown.size != target.size else { return }
        resize = shown.size.width == target.size.width ? .height(from: shown.size.height) : .bounds(from: shown.size)
    }
}
