import Foundation
import LoomGeometry
import LoomCore

extension TextBox: RevealTextBackend {
    var revealLineCount: Int { lines.count }
    func revealLine(_ i: Int) -> RevealTextLine {
        lines[i].revealLine(origin: origins[i])
    }

    func revealWidth(_ i: Int, shown: NSRange) -> (x: CGFloat, width: RevealTextWidth) {
        (origins[i].x, lines[i].revealWidth(shown: shown, skipsTokens: truncationSource != nil))
    }

    func makeRevealPath() -> CGMutablePath { CGMutablePath() }
    func copyRevealPath(_ path: CGMutablePath) -> CGMutablePath? { path.mutableCopy() }
    func addRevealRect(_ rect: CGRect, to path: CGMutablePath) { path.addRect(rect) }

    func revealPaths(_ counts: [Int], origin: CGPoint, bounds: CGRect) -> [CGPath] {
        revealMasks(counts, origin: origin, bounds: bounds)
    }
}
