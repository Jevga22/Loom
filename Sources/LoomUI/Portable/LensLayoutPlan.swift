import Foundation
import LoomGeometry

public enum LoomLensLayoutPlan {
    public static let highlightMatrix: [Float] = [
        1.1201999, -0.1894, -0.019, 0, 0.1471,
        -0.0563, 0.98709995, -0.0191, 0, 0.1471,
        -0.0563, -0.1893, 1.1574, 0, 0.1471,
        0, 0, 0, 1, 0,
    ]

    public static func setterSelectorName(for key: String) -> String {
        "set" + key.prefix(1).uppercased() + key.dropFirst() + ":"
    }

    public static func restingCornerRadius(for frame: CGRect) -> CGFloat {
        frame.height / 2
    }

    public static func restingChildBounds(for frame: CGRect) -> CGRect {
        CGRect(origin: .zero, size: frame.size)
    }

    public static func contentPortalIndex(sourceIndex: Int) -> Int {
        sourceIndex + 1
    }

    public static func stalePortalIDs<ID: Hashable>(existing: [ID], active: Set<ID>) -> [ID] {
        existing.filter { !active.contains($0) }
    }

    public static func hasSurface(hasSurfaceObject: Bool, hasMetal: Bool, progress: CGFloat) -> Bool {
        hasSurfaceObject || (hasMetal && progress > 0)
    }
}
