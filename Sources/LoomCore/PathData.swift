import CLoomBridge
import Foundation
import LoomGeometry

public protocol LoomPathSink: AnyObject {
    func pathMove(_ point: CGPoint)
    func pathLine(_ point: CGPoint)
    func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint)
    func pathQuad(_ point: CGPoint, control: CGPoint)
    func pathClose()
}

public enum LoomPathData {
    public static func parse(_ data: String, into path: LoomPathSink) -> Bool {
        let length = data.utf8.count
        guard length <= 64 << 10 else { return false }
        var values = [Double](repeating: 0, count: min(256 * 7, max(64, length)))
        var size = loom_path_data(data, length, &values, values.count)
        if size.length > values.count {
            values = [Double](repeating: 0, count: size.length)
            size = loom_path_data(data, length, &values, values.count)
        }
        var index = 0
        while index < size.length {
            switch values[index] {
            case 0:
                path.pathMove(CGPoint(x: values[index + 1], y: values[index + 2]))
                index += 3
            case 1:
                path.pathLine(CGPoint(x: values[index + 1], y: values[index + 2]))
                index += 3
            case 2:
                path.pathQuad(CGPoint(x: values[index + 3], y: values[index + 4]),
                              control: CGPoint(x: values[index + 1], y: values[index + 2]))
                index += 5
            case 3:
                path.pathCurve(CGPoint(x: values[index + 5], y: values[index + 6]),
                               control1: CGPoint(x: values[index + 1], y: values[index + 2]),
                               control2: CGPoint(x: values[index + 3], y: values[index + 4]))
                index += 7
            default:
                path.pathClose()
                index += 1
            }
        }
        return size.whole
    }
}

public enum LoomPathPlacement {
    public static func fit(_ box: CGRect, in size: CGSize) -> CGAffineTransform {
        guard box.width > 0 || box.height > 0, size.width > 0, size.height > 0 else { return .identity }
        let k = min(box.width > 0 ? size.width / box.width : .infinity, box.height > 0 ? size.height / box.height : .infinity)
        return CGAffineTransform(translationX: (size.width - box.width * k) / 2, y: (size.height - box.height * k) / 2)
            .scaledBy(x: k, y: k)
            .translatedBy(x: -box.minX, y: -box.minY)
    }

    public static func transform(boundingBox: CGRect, in size: CGSize, contentMode: String) -> CGAffineTransform {
        contentMode == "original" ? .identity : fit(boundingBox, in: size)
    }
}
