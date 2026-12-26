import Foundation
import LoomCore

struct LoomGlassLabelPlacement: Equatable {
    static let limit = 8192

    let key: String
    let width: Int
    let height: Int
    let rect: CGRect
    let baseline: CGPoint

    init?(_ text: String, advance: Double, origin: CGPoint, scale s: Double, light: Bool) {
        let x = floor((origin.x - 2) * s), y = floor((origin.y - 14) * s)
        width = Int(ceil((advance + 4) * s)) + 2
        height = Int(ceil(19 * s)) + 2
        guard width > 0, height > 0, width < Self.limit, height < Self.limit else { return nil }
        let left = origin.x * s - x, top = origin.y * s - y
        key = "\(light)|\(text)|\(width)x\(height)|\(Int((left * 64).rounded()))|\(Int((top * 64).rounded()))|\(s)"
        rect = CGRect(x: x / s, y: y / s, width: Double(width) / s, height: Double(height) / s)
        baseline = CGPoint(x: left, y: Double(height) - top)
    }
}
