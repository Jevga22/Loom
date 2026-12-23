import Foundation
import LoomGeometry

struct TabGroupPill: Equatable {
    let frame: CGRect
    let isLifted: Bool
    let lens: CGFloat
    let pill: CGFloat
    let plate: CGFloat

    static func dropped(_ frame: CGRect) -> CGRect { frame.insetBy(dx: 10, dy: 8) }
}

struct TabGroupRefresh: Equatable {
    enum Selection: Equatable {
        case jumps
        case slides
        case follows(reordering: Bool)
    }

    let placesItems: Bool
    let selection: Selection
}

struct TabGroupPoses {
    struct Pose: Equatable {
        var offset: CGFloat = 0
        var scale: CGFloat = 1

        var transform: LoomTransform3D { LoomTransform3D.identity.translatedBy(x: offset, y: 0, z: 0).scaledBy(x: scale, y: scale, z: 1) }
    }

    private var poses: [ObjectIdentifier: Pose] = [:]
    private var centers: [ObjectIdentifier: CGFloat] = [:]
    private var pixelScale: CGFloat = 0

    subscript(_ item: ObjectIdentifier) -> Pose { poses[item] ?? Pose() }

    mutating func set(_ item: ObjectIdentifier, offset: CGFloat?, scale: CGFloat?) -> Bool {
        let shown = self[item], next = Pose(offset: offset ?? shown.offset, scale: scale ?? shown.scale)
        poses[item] = next == Pose() ? nil : next
        return next != shown
    }

    mutating func keep(_ items: [ObjectIdentifier]) {
        let items = Set(items)
        poses = poses.filter { items.contains($0.key) }
        centers = centers.filter { items.contains($0.key) }
    }

    mutating func reset() { poses.removeAll() }

    mutating func place(_ items: [(item: ObjectIdentifier, center: CGFloat)], pixelScale: CGFloat) {
        for (item, center) in items { centers[item] = center }
        self.pixelScale = pixelScale
    }

    func isPlaced(_ items: [(item: ObjectIdentifier, center: CGFloat)], pixelScale: CGFloat) -> Bool {
        pixelScale == self.pixelScale && items.allSatisfy { centers[$0.item] == $0.center }
    }
}

extension LoomTabGroupState {
    func refresh(after change: Change, lensChanged: Bool, pickedUp: Bool, moved: () -> Bool) -> TabGroupRefresh {
        if lensChanged || change.rebuilds { return TabGroupRefresh(placesItems: true, selection: .jumps) }
        let places = gesture == nil && !pickedUp && moved()
        if change.selects && gesture == nil { return TabGroupRefresh(placesItems: places, selection: .slides) }
        return TabGroupRefresh(placesItems: places, selection: .follows(reordering: reorderGesture != nil || pickedUp))
    }

    func isLifted(reduceMotion: Bool) -> Bool { selectionGesture != nil && !reduceMotion }

    func pill(in layout: LoomTabGroupLayout, nativeLens: Bool, reduceMotion: Bool, origin: CGPoint, press: LoomGlassStretch?, item: (Int) -> (rest: CGRect, offset: CGFloat)) -> TabGroupPill {
        let lifted = isLifted(reduceMotion: reduceMotion), shows: CGFloat = reorderGesture != nil && !reduceMotion ? 0 : 1
        var frame: CGRect
        if reorderGesture != nil, layout.itemFrames.indices.contains(selectedIndex) {
            let (rest, offset) = item(selectedIndex)
            frame = layout.selectionFrame(over: rest, at: selectedIndex, offset: offset)
        } else {
            frame = layout.selectionFrame(at: shownPosition, lifted: lifted, nativeLens: nativeLens).offsetBy(dx: -origin.x, dy: -origin.y)
        }
        if stretches, lifted, let press { frame = LoomTabGroupLayout.stretched(frame, by: press) }
        return TabGroupPill(frame: frame, isLifted: lifted, lens: nativeLens ? shows : 0, pill: nativeLens ? 0 : shows, plate: !nativeLens && lifted ? 1 : 0)
    }

    func item(at point: CGPoint, in layout: LoomTabGroupLayout, shownCenter: (Int) -> CGFloat) -> Int? {
        guard count > 0 else { return nil }
        guard allowsReordering else { return layout.index(at: point) }
        return (0 ..< count).min { abs(shownCenter($0) - point.x) < abs(shownCenter($1) - point.x) }
    }

    func stretch(at point: CGPoint) -> CGPoint? {
        guard stretches, let start = gesture?.start else { return nil }
        return CGPoint(x: point.x - start.x, y: point.y - start.y)
    }
}
