import Foundation
import LoomCore

struct LoomGlassStretch: Equatable {
    var scaleX: Double
    var scaleY: Double
    var tx: Double
    var ty: Double

    static let identity = LoomGlassStretch(scaleX: 1, scaleY: 1, tx: 0, ty: 0)
}

enum LoomGlassPressAnswer {
    case glass(Element)
    case outside
    case nobody
}

enum LoomGlassTouchPlan {
    private static func field(_ v: Value, _ name: String) -> Value? {
        if case let .record(r) = v { return r[name] }
        return nil
    }

    static func isInteractive(_ e: Element) -> Bool {
        let v = e.style.backdrop
        guard field(v, "material")?.text == "glass" else { return false }
        return field(v, "interactive")?.isTruthy ?? false
    }

    static func target(_ e: Element) -> Element? {
        var c: Element? = e
        while let x = c {
            if isInteractive(x) { return x }
            c = x.parent
        }
        return ancestorPressed(e)
    }

    static func answer(to e: Element) -> LoomGlassPressAnswer {
        guard !e.style.disabled else { return .nobody }
        guard let glass = target(e) else { return .outside }
        return glass.style.disabled ? .nobody : .glass(glass)
    }

    static func ancestorPressed(_ e: Element) -> Element? {
        for child in e.children {
            if isInteractive(child), field(child.style.backdrop, "ancestorPress")?.isTruthy == true { return child }
            if child.kind.isTransparent, let found = ancestorPressed(child) { return found }
        }
        return nil
    }

    static func stretch(size: CGSize, tracking: Bool, delta: CGPoint) -> LoomGlassStretch {
        let width = max(1, Double(size.width)), height = max(1, Double(size.height))
        let aspect = width / height
        guard tracking else { return .identity }
        let base = 1 + 4 / (width < height ? height : width)
        let x = Double(delta.x) / aspect
        let y = Double(delta.y)
        let length = (x * x + y * y).squareRoot()
        guard length != 0 else { return LoomGlassStretch(scaleX: base, scaleY: base, tx: 0, ty: 0) }
        let nx = x / length, ny = y / length
        let k = -1 / ((length / height) / (5 * aspect) + 1) + 1
        let extra = (height + 16 / aspect) / height - 1
        let t = extra * k * aspect
        let scaleX: Double
        let scaleY: Double
        if abs(nx) > abs(ny) {
            let d = abs(nx) - abs(ny)
            scaleX = base * (1 + t * d)
            scaleY = base * (1 / (1 + t * d))
        } else {
            let d = abs(ny) - abs(nx)
            scaleX = base * (1 / (1 + t * d))
            scaleY = base * (1 + t * d)
        }
        return LoomGlassStretch(scaleX: scaleX, scaleY: scaleY, tx: nx * 24 * k, ty: ny * 24 * k)
    }
}
