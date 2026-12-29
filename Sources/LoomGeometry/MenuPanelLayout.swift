import CLoomBridge
import Foundation

package typealias LoomMenuPanelLayout = CLoomBridge.LoomMenuPanelLayout

extension LoomMenuPanelLayout {
    package init(bounds: CGRect, body: CGRect?, backdrop: CGRect?, clipsBackdrop: Bool, hostsContent: Bool) {
        self = loom_menu_layout(.init(bounds), .init(body), .init(backdrop), clipsBackdrop, hostsContent)
    }

    package var shape: CGRect { shapeRect.frame }
    package var backdrop: CGRect { backdropRect.frame }
    package var effect: CGRect { effectRect.frame }
    package var contentHost: CGRect { hostRect.frame }
    package var content: CGRect { contentRect.frame }
    package var hairline: CGRect { loom_menu_hairline(self).frame }

    package static func corner(_ radius: CGFloat, in rect: CGRect) -> CGFloat { loom_menu_corner(radius, .init(rect)) }

    package enum Hit { case content, panel, siblings }

    package static func hit(at point: CGPoint, body: CGRect?, backdrop: CGRect?, glass: Bool, revealed: @autoclosure () -> Bool) -> Hit {
        let hit = loom_menu_hit(.init(point), .init(body), .init(backdrop), glass)
        if hit.testContent && revealed() { return .content }
        return hit.siblings ? .siblings : .panel
    }
}

extension LoomMenuPlacement {
    package static let shadowInset: CGFloat = 40

    package static func surfaceSize(content: CGSize) -> CGSize { loom_menu_surface_size(.init(content)).frame.size }
    package static func panelFrame(in surface: CGSize) -> CGRect { loom_menu_panel_frame(.init(surface)).frame }

    package static func topPanelContentFrame(in frame: CGRect, content: CGSize, extra: CGFloat, flipped: Bool = false) -> CGRect {
        loom_menu_panel_content(.init(frame), .init(content), extra, flipped).frame
    }

    package static func hostFrame(containing frames: [CGRect]) -> CGRect? {
        let rect = loom_menu_host_frame(frames.map { LoomControlRect($0) }, frames.count)
        return rect.width.isNaN ? nil : rect.frame
    }
}
