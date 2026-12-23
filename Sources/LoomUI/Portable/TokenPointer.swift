import Foundation

struct LoomTokenHit<Token: AnyObject> {
    let token: Token
    let onClear: Bool

    init?(at point: CGPoint, in tokens: [Token], frame: (Token) -> CGRect, clear: (Token) -> CGRect) {
        guard let token = tokens.last(where: { frame($0).contains(point) }) else { return nil }
        let origin = frame(token).origin
        self.token = token
        onClear = clear(token).contains(CGPoint(x: point.x - origin.x, y: point.y - origin.y))
    }
}

struct LoomTokenPress<Token: AnyObject> {
    enum Click { case remove(Token), select(Token) }

    private var pressed: LoomTokenHit<Token>?

    mutating func press(_ hit: LoomTokenHit<Token>?, enabled: Bool, placeholder: Bool) -> Bool {
        guard enabled else { return false }
        pressed = hit
        return hit == nil && placeholder
    }

    mutating func cancel() { pressed = nil }

    mutating func release(_ hit: @autoclosure () -> LoomTokenHit<Token>?, enabled: Bool) -> Click? {
        defer { pressed = nil }
        guard enabled, let pressed, let hit = hit(), hit.token === pressed.token else { return nil }
        return pressed.onClear && hit.onClear ? .remove(hit.token) : .select(hit.token)
    }
}

struct LoomTokenScroll: Equatable {
    static let lineHeight: CGFloat = 10

    private(set) var offset: CGFloat = 0
    var content = LoomTokenFlow.minimumHeight
    var size: CGSize

    var limit: CGFloat { max(0, content - size.height) }
    var overflows: Bool { content > size.height }
    var bounds: CGRect { CGRect(origin: CGPoint(x: 0, y: offset), size: size) }
    var knob: CGRect? { LoomTokenFlow.knob(content: content, visible: size, offset: offset) }

    init(size: CGSize) { self.size = size }

    mutating func move(to y: CGFloat) -> Bool {
        let target = min(max(0, y), limit)
        guard offset != target else { return false }
        offset = target
        return true
    }

    func wheelTarget(_ delta: CGFloat, precise: Bool) -> CGFloat {
        offset - (precise ? delta : delta * Self.lineHeight)
    }

    func hostRect(_ rect: CGRect, in frame: CGRect) -> CGRect {
        rect.offsetBy(dx: frame.minX, dy: frame.minY - offset)
    }

    func visibleRect(_ rect: CGRect, in frame: CGRect) -> CGRect? {
        let visible = rect.intersection(bounds)
        return visible.isEmpty ? nil : hostRect(visible, in: frame)
    }
}
