import Foundation
import LoomGeometry

enum LoomGlassTierLayoutPlan {
    static let tierLimit = 3
    static let poolLimit = 16

    static func blendingInsertIndex(sublayerCount: Int, firstContentIndex: Int?) -> Int {
        firstContentIndex ?? sublayerCount
    }

    static func needsBlendingReorder(currentIndex: Int?, expectedIndex: Int) -> Bool {
        currentIndex.map { $0 + 1 } != expectedIndex
    }

    static func shouldDeferResize(blends: Bool, currentSize: CGSize, nextSize: CGSize) -> Bool {
        blends && currentSize.height == nextSize.height && currentSize.width > 0 && nextSize.width > 0
    }

    static func keptBounds(currentWidth: CGFloat, nextWidth: CGFloat, height: CGFloat) -> CGRect {
        CGRect(x: 0, y: 0, width: min(currentWidth, nextWidth), height: height)
    }

    static func allMembersFit(kept: CGRect, frames: [CGRect]) -> Bool {
        frames.allSatisfy { $0.isNull || kept.contains($0) }
    }

    static func canAllocateTier(existingCount: Int) -> Bool {
        existingCount < tierLimit
    }

    static func shouldPoolTier(poolCount: Int) -> Bool {
        poolCount < poolLimit
    }
}
