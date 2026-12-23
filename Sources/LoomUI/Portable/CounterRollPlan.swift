import Foundation
import LoomCore

struct CounterRollPlan {
    struct Glyph: Equatable {
        let segment: LoomCounterText.Segment
        var position: CGPoint
        var animates = false
    }

    enum Step: Equatable {
        case keep(Int)
        case revive(Int, replacing: Int?)
        case enter(replacing: Int?)
    }

    let direction: CGFloat
    let removed: [Int]
    let steps: [Step]

    init(from old: [Glyph], leaving: [Glyph], to next: [Glyph], animated: Bool, reversed: Bool) {
        let match = LoomCounterText.Match(old.map(\.segment.text), next.map(\.segment.text))
        direction = LoomCounterText.isNondecreasing(from: old.map(\.segment), to: next.map(\.segment)) != reversed ? 1 : -1
        removed = match.removed
        func left(_ i: Int, at position: CGPoint) -> Glyph { Glyph(segment: old[i].segment, position: position, animates: true) }
        var leaving = animated ? leaving + match.removed.map { left($0, at: old[$0].position) } : []
        steps = next.enumerated().map { j, glyph in
            if let i = match.kept(j) { return .keep(i) }
            let replaced = match.replaced(j)
            guard animated else { return .enter(replacing: replaced) }
            let revived = leaving.firstIndex { $0.animates && $0.segment == glyph.segment && $0.position == glyph.position }
            if let i = replaced {
                if revived == nil, old[i].animates { return .keep(i) }
                leaving.append(left(i, at: glyph.position))
            }
            guard let revived else { return .enter(replacing: replaced) }
            leaving.remove(at: revived)
            return .revive(revived, replacing: replaced)
        }
    }

    static func swappedDigits(from old: [LoomCounterText.Segment], to next: [LoomCounterText.Segment]) -> [Int]? {
        guard old.count == next.count else { return nil }
        let changed = next.indices.filter { old[$0].text != next[$0].text }
        let digits = changed.allSatisfy { i in [old[i], next[i]].allSatisfy { $0.numeric && $0.text.utf8.count == 1 } }
        return changed.isEmpty || !digits ? nil : changed
    }
}

struct CounterGlyphLayout: Equatable {
    static let pad: CGFloat = 4

    let phase: CGFloat
    let size: CGSize
    let anchor: CGPoint
    var inset: Insets { Insets(top: Self.pad, leading: Self.pad + phase, bottom: Self.pad, trailing: Self.pad + 1 - phase) }

    init(text: CGSize, offset: CGFloat, advance: CGFloat, mid: CGFloat, scale: CGFloat) {
        let pad = Self.pad, scale = max(1, scale)
        phase = offset - floor(offset * scale) / scale
        size = CGSize(width: text.width + pad * 2 + 1, height: text.height + pad * 2)
        anchor = CGPoint(x: (pad + phase + advance / 2) / size.width, y: (pad + mid) / size.height)
    }

    static func origin(of size: CGSize, in content: CGRect, align: Align) -> CGPoint {
        let dx: CGFloat
        switch align {
        case .center: dx = ((content.width - size.width) / 2).rounded()
        case .end: dx = content.width - size.width
        default: dx = 0
        }
        return CGPoint(x: content.minX + max(0, dx), y: content.minY + max(0, ((content.height - size.height) / 2).rounded()))
    }

    static func slide(from old: CGPoint, to new: CGPoint, widest: CGFloat) -> CGFloat? {
        let dx = old.x - new.x
        return dx != 0 && abs(dx) <= widest ? dx : nil
    }
}
