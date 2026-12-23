import Foundation
import LoomCore

struct LoomLinearLayout {
    enum Step { case keep, follow, place }

    private struct Placement: Equatable {
        let bounds: CGRect
        let scale: CGFloat
        let height: CGFloat
        let insets: Insets
    }

    private(set) var playback: LoomLinearOptions.Playback?
    private var placement: Placement?
    private var value: CGFloat = 0
    private var followsPlayback = false
    private var playbackChanged = false

    mutating func invalidate() { placement = nil }

    mutating func play(_ next: LoomLinearOptions.Playback?) {
        guard next != playback else { return }
        if (next == nil) != (playback == nil) { invalidate() } else { playbackChanged = true }
        playback = next
    }

    mutating func step(to next: CGFloat, geometry: LoomLinearGeometry, bounds: CGRect, scale: CGFloat, scrubbing: Bool, animated: Bool) -> Step {
        let target = Placement(bounds: bounds, scale: scale, height: geometry.height, insets: geometry.insets)
        if !animated, placement == target {
            if value == next, !playbackChanged { return .keep }
            if followsPlayback, playback != nil, !scrubbing, geometry.keepsPlaybackLayout(from: value, to: next) {
                value = next
                playbackChanged = false
                return .follow
            }
        }
        placement = target
        value = next
        playbackChanged = false
        followsPlayback = playback != nil && !scrubbing
        return .place
    }
}
