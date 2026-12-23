import Foundation
import LoomCore
import LoomGeometry

public enum LoomIconRasterPolicy {
    public static func solidColor(_ content: VectorContent) -> UInt32? {
        var rgb: UInt32?
        for node in content.nodes where !node.group {
            for (paint, opacity, drawn) in [(node.fill, node.fillOpacity, true), (node.stroke, node.strokeOpacity, node.strokeWidth > 0)] where drawn && opacity > 0 {
                let value: UInt32
                switch paint {
                case .none: continue
                case .gradient: return nil
                case .current: value = 0
                case let .color(c):
                    if c & 0xff == 0 { continue }
                    value = c >> 8
                }
                if let rgb, rgb != value { return nil }
                rgb = value
            }
        }
        return (rgb ?? 0) << 8 | 0xff
    }

    public static func pixelSize(size: CGSize, scale: CGFloat) -> (width: Int, height: Int)? {
        guard size.width > 0, size.height > 0, scale > 0, scale <= 8 else { return nil }
        let width = size.width * scale
        let height = size.height * scale
        guard width > 0, height > 0, width <= 4096, height <= 4096 else { return nil }
        return (Int(width.rounded(.up)), Int(height.rounded(.up)))
    }

    public static func density(_ device: CGAffineTransform, drawing size: CGSize, in rect: CGRect) -> CGFloat {
        let fit = size.width > 0 && size.height > 0 && rect.width > 0 && rect.height > 0 ? max(rect.width / size.width, rect.height / size.height) : 1
        return max(hypot(device.a, device.b), hypot(device.c, device.d)) * fit
    }

    public static func scales(density: CGFloat?) -> ClosedRange<Int> {
        guard let density else { return 1...2 }
        return density > 1 ? 2...2 : 1...1
    }
}
