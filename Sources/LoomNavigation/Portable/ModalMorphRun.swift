import CLoomBridge
import LoomCore
import Foundation
import LoomCoreAnimation

typealias ModalMorphRun = LoomModalRun

extension LoomModalRun {
    struct Finish: Equatable {
        let showsModal: Bool, removesBubble: Bool
    }

    init(opening: Bool, landsLive: Bool) { self = loom_modal_run(opening, landsLive) }

    static func movesContent(of size: CGSize) -> Bool {
        loom_nav_moves(size.width, size.height)
    }

    static func canStart(reducesMotion: Bool, hasContent: Bool, control: CGRect, modal: CGRect) -> Bool {
        loom_nav_morph(reducesMotion, hasContent, .init(control), .init(modal))
    }

    var isOpening: Bool { loom_modal_run_opening(self) }

    mutating func play(_ motion: ModalMotion) -> UInt64 { loom_modal_run_play(&self, motion) }

    func retargeted(to modal: CGRect, springs: ModalMotion.Springs, elapsed: () -> Double) -> ModalMotion? {
        guard loom_modal_run_target(self, .init(modal)) else { return nil }
        return motion.retargeted(to: modal, at: elapsed(), springs: springs)
    }

    enum Stop: UInt8 { case outdated, waits, finishes }

    func stopped(_ generation: UInt64) -> Stop {
        Stop(rawValue: loom_modal_run_stopped(self, generation)) ?? .outdated
    }

    mutating func finish() -> Finish? { complete(false) }
    mutating func cancel() -> Finish? { complete(true) }

    private mutating func complete(_ cancel: Bool) -> Finish? {
        let result = loom_modal_run_finish(&self, cancel)
        return result.restore ? Finish(showsModal: result.show, removesBubble: result.remove) : nil
    }
}
