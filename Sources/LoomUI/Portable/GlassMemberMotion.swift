import Foundation
import LoomCore

enum LoomGlassMemberStep: Equatable {
    case settle(CGRect)
    case follow(from: CGRect?)
    case wait(at: CGRect, moves: Bool)

    static func next(to frame: CGRect, from held: CGRect?, initialFrame: CGRect, start: Double, now: Double, visible: () -> CGRect?) -> Self {
        guard let held else {
            guard initialFrame != frame else { return .settle(frame) }
            return start > now ? .wait(at: initialFrame, moves: true) : .follow(from: initialFrame)
        }
        guard start > now else { return .follow(from: nil) }
        return visible().map { .wait(at: $0, moves: true) } ?? .wait(at: held, moves: false)
    }
}

enum LoomGlassMemberPress {
    struct Shift: Equatable {
        let anchor: CGPoint
        let content: CGPoint

        init(from model: LoomGlassPlacementFrame, to held: LoomGlassPlacementFrame) {
            anchor = CGPoint(x: held.position.x - model.position.x, y: held.position.y - model.position.y)
            content = CGPoint(x: held.origin.x - model.origin.x - (held.bounds.minX - model.bounds.minX),
                              y: held.origin.y - model.origin.y - (held.bounds.minY - model.bounds.minY))
        }
    }

    static func anchors<Layer>(_ path: [(layer: Layer, shift: Shift)], of model: (Layer) -> (id: ObjectIdentifier, anchor: CGPoint)?) -> [ObjectIdentifier: CGPoint] {
        var anchors: [ObjectIdentifier: CGPoint] = [:]
        var moved = CGPoint.zero
        for (layer, shift) in path.reversed() {
            if let (id, anchor) = model(layer) { anchors[id] = CGPoint(x: anchor.x + moved.x + shift.anchor.x, y: anchor.y + moved.y + shift.anchor.y) }
            moved.x += shift.content.x
            moved.y += shift.content.y
        }
        return anchors
    }

    struct Spring: Equatable {
        static let placement = Spring(mass: 5, stiffness: 900, damping: 88, duration: 0.3)

        let mass: CGFloat
        let stiffness: CGFloat
        let damping: CGFloat
        let duration: Double

        func speed(settling: Double) -> Float { Float(settling / duration) }
    }

    static func changes(from current: CGFloat, to scale: CGFloat, holds: @autoclosure () -> Bool) -> Bool {
        current != scale && holds()
    }

    static func kept<Layer: AnyObject, Frame>(_ previous: [(layer: Layer, frame: Frame)], in placed: [Layer]) -> [(layer: Layer, frame: Frame)] {
        previous.filter { entry in placed.contains { $0 === entry.layer } }
    }

    static func scaled(_ frame: CGRect, by scale: CGFloat, around anchor: CGPoint) -> CGRect {
        guard scale != 1 else { return frame }
        return CGRect(x: anchor.x + (frame.minX - anchor.x) * scale, y: anchor.y + (frame.minY - anchor.y) * scale,
                      width: frame.width * scale, height: frame.height * scale)
    }

    static func offset(of frame: CGRect, around anchor: CGPoint, scaleX: CGFloat, scaleY: CGFloat) -> CGPoint {
        CGPoint(x: (scaleX - 1) * (frame.midX - anchor.x), y: (scaleY - 1) * (frame.midY - anchor.y))
    }
}
