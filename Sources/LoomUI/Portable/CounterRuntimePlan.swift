import Foundation
import LoomGeometry

public enum LoomCounterRuntimePlan {
    public static func shouldForceDigits(monospaced: Bool?) -> Bool {
        monospaced != true
    }

    public static func midpointY(baseline: CGFloat, capHeight: CGFloat) -> CGFloat {
        baseline - capHeight / 2
    }

    public static func morphHeight(ascender: CGFloat, descender: CGFloat) -> CGFloat {
        ascender - descender
    }

    public static func canReuseDigitSwap(previousBoxCount: Int, previousOffsetCount: Int, nextSegmentCount: Int) -> Bool {
        previousBoxCount == nextSegmentCount && previousOffsetCount == nextSegmentCount
    }

    public static func rtlAdvance(left: CGFloat, width: CGFloat) -> CGFloat {
        2 * left + width
    }
}
