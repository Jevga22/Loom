import Foundation

package struct LoomMenuPanelLayout: Equatable {
    package let shape: CGRect
    package let backdrop: CGRect
    package let effect: CGRect
    package let contentHost: CGRect
    package let content: CGRect

    package init(bounds: CGRect, body: CGRect?, backdrop collapsed: CGRect?, clipsBackdrop: Bool, hostsContent: Bool) {
        let body = body ?? bounds
        shape = collapsed ?? bounds
        backdrop = collapsed ?? body
        contentHost = CGRect(origin: .zero, size: backdrop.size)
        effect = clipsBackdrop ? contentHost : backdrop
        content = hostsContent ? body.offsetBy(dx: -backdrop.minX, dy: -backdrop.minY) : body
    }

    package var hairline: CGRect { shape.insetBy(dx: -0.5, dy: -0.5) }

    package static func corner(_ radius: CGFloat, in rect: CGRect) -> CGFloat {
        min(radius, rect.width / 2, rect.height / 2)
    }

    package enum Hit: Equatable {
        case content
        case panel
        case siblings
    }

    package static func hit(at point: CGPoint, body: CGRect?, backdrop: CGRect?, glass: Bool, revealed: @autoclosure () -> Bool) -> Hit {
        let collapsed = glass || backdrop == body ? nil : backdrop
        if let collapsed, !collapsed.contains(point) { return .panel }
        if revealed() { return .content }
        return collapsed == nil ? .siblings : .panel
    }
}

extension LoomMenuPlacement {
    package static let shadowInset: CGFloat = 40

    package static func surfaceSize(content: CGSize) -> CGSize {
        CGSize(width: content.width + inset * 2, height: content.height + inset * 2)
    }

    package static func panelFrame(in surface: CGSize) -> CGRect {
        CGRect(x: inset, y: inset, width: max(0, surface.width - inset * 2), height: max(0, surface.height - inset * 2))
    }

    package static func topPanelContentFrame(in frame: CGRect, content: CGSize, extra: CGFloat) -> CGRect {
        CGRect(x: floor((frame.width - content.width) / 2), y: extra, width: content.width, height: content.height)
    }

    package static func hostFrame(containing frames: [CGRect]) -> CGRect? {
        let bounds = frames.reduce(CGRect.null) { $0.union($1) }
        guard !bounds.isNull else { return nil }
        return bounds.insetBy(dx: -shadowInset, dy: -shadowInset).integral
    }
}
