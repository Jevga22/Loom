import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

package struct ModalMorphCorners: Equatable {
    package let bottomLeft: CGFloat, bottomRight: CGFloat, topRight: CGFloat, topLeft: CGFloat
}

package typealias ModalMorphStyle = LoomModalStyle

extension LoomModalStyle {
    package init(cornerRadius: CGFloat, controlCornerRadius: CGFloat, controlCorners: UInt, borderWidth: CGFloat, backgroundAlpha: CGFloat?, hasControl: Bool) {
        self.init(radius: cornerRadius, controlRadius: controlCornerRadius, border: borderWidth, alpha: Double(backgroundAlpha ?? 1),
                  shadow: NavigationLayout.shadowOpacity, corners: UInt8(truncatingIfNeeded: controlCorners), hasControl: hasControl)
    }
}

struct ModalMorphLanding {
    let frame: CGRect, viewport: CGRect
    var area: CGFloat { loom_nav_landing(.init(frame), .init(viewport), .nan, 0, 0) }

    func coverage(at offset: CGPoint) -> CGFloat {
        loom_nav_landing(.init(frame), .init(viewport), area, offset.x, offset.y)
    }
}

package typealias ModalMorphFrame = LoomModalFrame

extension LoomModalFrame {
    package var rect: CGRect { box.tokenRect }
    package var radii: ModalMorphCorners {
        .init(bottomLeft: corners.0, bottomRight: corners.1, topRight: corners.2, topLeft: corners.3)
    }
    package var contentPosition: CGPoint { CGPoint(x: position.x, y: position.y) }
    package var landingOffset: CGPoint? { landed ? CGPoint(x: offset.x, y: offset.y) : nil }
    var controlSize: CGSize { CGSize(width: control.width, height: control.height) }
    var bounds: CGRect { CGRect(origin: .zero, size: rect.size) }
    package var controlPosition: CGPoint { CGPoint(x: rect.width / 2, y: rect.height / 2) }
    package var controlBounds: CGRect { CGRect(origin: .zero, size: controlSize) }

    func position(anchor: CGPoint) -> CGPoint {
        CGPoint(x: rect.minX + anchor.x * rect.width, y: rect.minY + anchor.y * rect.height)
    }
}

extension ModalMotion {
    static func springs(opening: Bool) -> Springs { loom_modal_springs(opening).values }

    func morph(from control: CGRect, count: Int, style: ModalMorphStyle, contentSize: CGSize, contentAnchor: CGPoint,
               landing: ModalMorphLanding? = nil, centerInLanding: (CGPoint) -> CGPoint = { $0 }) -> [ModalMorphFrame] {
        (0 ..< count).map { index in
            let fraction = Double(index) / Double(count - 1)
            let sample = loom_modal_sample(self, fraction)
            let rect = sample.rect.tokenRect
            let center = landing == nil ? .zero : centerInLanding(CGPoint(x: rect.midX, y: rect.midY))
            return loom_modal_frame(style, .init(control), target, .init(width: contentSize.width, height: contentSize.height),
                .init(x: contentAnchor.x, y: contentAnchor.y), .init(landing?.frame ?? .zero), .init(landing?.viewport ?? .zero),
                landing != nil, .init(x: center.x, y: center.y), fraction, sample)
        }
    }

    static func contentSize(_ size: CGSize) -> CGSize {
        let content = loom_modal_content(.init(width: size.width, height: size.height))
        return CGSize(width: content.width, height: content.height)
    }

    static func displayedBounds(_ bounds: CGRect, layerSize: CGSize, anchor: CGPoint, transform t: CGAffineTransform) -> CGRect {
        loom_modal_displayed(.init(bounds), .init(width: layerSize.width, height: layerSize.height),
                             .init(x: anchor.x, y: anchor.y), t.a, t.b, t.c, t.d, t.tx, t.ty).tokenRect
    }
}
