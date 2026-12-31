import Foundation
import LoomCore

protocol LoomMenuPointHost {
    func absoluteFrame(_ e: Element) -> CGRect
    func menuSegments(_ e: Element, at point: CGPoint) -> (x: CGFloat, slots: [CGRect])?
    func tapModifiers(onPress: Bool) -> Value
}

extension LoomMenuPointHost {
    func menuPointArguments(_ e: Element, at point: CGPoint) -> [Value] {
        let frame = absoluteFrame(e)
        return [.double(Double(point.x - frame.minX)), .double(Double(point.y - frame.minY)), .double(Double(point.x)), .double(Double(point.y)), .int(segmentIndex(e, at: point))]
    }
    func segmentIndex(_ e: Element, at point: CGPoint) -> Int {
        guard e.kind == .segments, let segments = menuSegments(e, at: point) else { return -1 }
        return segments.slots.firstIndex { segments.x >= $0.minX && segments.x < $0.maxX } ?? -1
    }
    func tapPointArguments(_ e: Element, _ local: CGPoint?) -> [Value] {
        guard e.style.tapPoint else { return [] }
        let frame = absoluteFrame(e), p = local ?? CGPoint(x: frame.width / 2, y: frame.height / 2)
        return [.double(Double(p.x)), .double(Double(p.y)), .double(Double(frame.minX + p.x)), .double(Double(frame.minY + p.y)), tapModifiers(onPress: e.style.tapOnPress)]
    }
    func menuPoint(_ element: Element, at local: CGPoint?) -> CGPoint {
        let frame = absoluteFrame(element), p = local ?? CGPoint(x: frame.width / 2, y: frame.height / 2)
        return CGPoint(x: frame.minX + p.x, y: frame.minY + p.y)
    }
}
