#if DEBUG || LOOM_BENCH || LOOM_PORTABLE
import Foundation

enum GPUIReach {
    static func frame(of bounds: CGRect, anchor: CGPoint, position: CGPoint) -> CGRect {
        CGRect(x: position.x - anchor.x * bounds.size.width, y: position.y - anchor.y * bounds.size.height,
               width: bounds.size.width, height: bounds.size.height)
    }

    static func moving(_ drawn: CGRect, of bounds: CGRect, anchor: CGPoint, position: CGPoint, scale: CGFloat?, positions: CGRect?) -> CGRect {
        var drawn = drawn.offsetBy(dx: -bounds.origin.x - anchor.x * bounds.size.width, dy: -bounds.origin.y - anchor.y * bounds.size.height)
        if let scale {
            let radius = scale * hypot(max(abs(drawn.minX), abs(drawn.maxX)), max(abs(drawn.minY), abs(drawn.maxY)))
            drawn = CGRect(x: -radius, y: -radius, width: 2 * radius, height: 2 * radius)
        }
        var places = CGRect(origin: position, size: .zero)
        if let positions { places = places.union(positions) }
        return CGRect(x: places.minX + drawn.minX, y: places.minY + drawn.minY, width: places.width + drawn.width, height: places.height + drawn.height)
    }

    static func shadow(of box: CGRect, x: Float, y: Float, reach: CGFloat) -> CGRect {
        box.offsetBy(dx: CGFloat(x), dy: CGFloat(y)).insetBy(dx: -reach, dy: -reach)
    }
}

protocol GPUIDrawnNode {
    var isHidden: Bool { get }
    var opacity: Float { get }
    var masksToBounds: Bool { get }
    var box: CGRect { get }
    var frame: CGRect { get }
    var isTransformed: Bool { get }
    var castsShadow: Bool { get }
    var drawsFreely: Bool { get }
}

extension GPUIDrawnNode {
    var isShown: Bool { !isHidden && opacity > 0.001 }
}

protocol GPUIDrawnSpace {
    func rect(_ value: CGRect) -> CGRect
}

protocol GPUIDrawnTree: AnyObject {
    associatedtype Node: GPUIDrawnNode
    associatedtype Space: GPUIDrawnSpace
    func children(of node: Node) -> [Node]
    func readIfStale(_ node: Node)
    func pictureArea(of node: Node) -> CGRect?
    func drawingArea(of node: Node) -> CGRect?
    func space(of child: Node, in parent: Node, _ space: Space) -> Space
}

extension GPUIDrawnTree {
    func overflows(_ node: Node) -> Bool {
        if node.drawsFreely { return true }
        let area = node.box.insetBy(dx: -0.01, dy: -0.01)
        for child in children(of: node) {
            readIfStale(child)
            guard child.isShown else { continue }
            guard !child.isTransformed, area.contains(child.frame) || child.box.isEmpty, !child.castsShadow || child.masksToBounds else { return true }
            if !child.masksToBounds, overflows(child) { return true }
        }
        return false
    }

    func outline(of node: Node, in space: Space) -> CGRect {
        var area = space.rect(node.box)
        guard !node.masksToBounds else { return area }
        if let picture = pictureArea(of: node) { area = area.union(space.rect(picture)) }
        if let drawing = drawingArea(of: node) { area = area.union(space.rect(drawing)) }
        for child in children(of: node) {
            readIfStale(child)
            guard child.isShown else { continue }
            area = area.union(outline(of: child, in: self.space(of: child, in: node, space)))
        }
        return area
    }
}
#endif
