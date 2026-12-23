import Foundation
import LoomCore
import LoomNavigation

public enum LoomModalMorphContext {
    public struct Snapshot {
        public let image: CGImage
        public let screenRect: CGRect

        public init(image: CGImage, screenRect: CGRect) {
            self.image = image
            self.screenRect = screenRect
        }
    }

    public static let snapshotMaxAge: CFAbsoluteTime = ModalMorphSource.snapshotMaxAge
    public static let ownerMaxAge: CFAbsoluteTime = ModalMorphSource.ownerMaxAge

    public static var acceptsOwner: (LoomHost) -> Bool = { $0 is LoomAttributedText || $0 is LoomPresentationHost }

    static let sources = ModalContextPolicy<AnyObject>()
    private static let regions = ModalContextPolicy<InteractionContentAnchor.Region>()

    public static var currentRegion: (() -> InteractionContentAnchor.Region?)? { regions.current }

    public static func withRegion<Result>(_ region: (() -> InteractionContentAnchor.Region?)?, perform action: () throws -> Result) rethrows -> Result {
        try regions.withSource(region, perform: action)
    }

    private static let handoff = ModalMorphHandoff<CGImage, AnyObject>()

    public static func withSource<Result>(_ source: (() -> AnyObject?)?, perform action: () throws -> Result) rethrows -> Result {
        try sources.withSource(source, perform: action)
    }

    public static func withSource<Result>(host: AnyObject?, perform action: () throws -> Result) rethrows -> Result {
        try sources.withSource(host: host as? LoomHost, perform: action)
    }

    public static func register(image: CGImage, screenRect: CGRect) {
        let registration = handoff.register(image: image, screenRect: screenRect, at: CFAbsoluteTimeGetCurrent())
        DispatchQueue.main.asyncAfter(deadline: .now() + ModalMorphSource.snapshotExpiry) {
            handoff.expire(registration)
        }
    }

    public static func clear() {
        handoff.clear()
    }

    public static var hasSnapshot: Bool { handoff.hasSnapshot }

    public static func consumeSnapshot() -> Snapshot? {
        handoff.consumeSnapshot(at: CFAbsoluteTimeGetCurrent()).map { Snapshot(image: $0.image, screenRect: $0.screenRect) }
    }

    public static func registerOwner(_ host: LoomHost) {
        handoff.registerOwner(acceptsOwner(host) ? host : nil, at: CFAbsoluteTimeGetCurrent())
    }

    public static func clearOwner(_ host: LoomHost) {
        handoff.clearOwner(host)
    }

    static func takeOwner() -> AnyObject? {
        handoff.consumeOwner(at: CFAbsoluteTimeGetCurrent()) { ($0 as? LoomHost)?.attachedBounds }
    }
}

extension LoomModalMorph {
    public static var roundedCornerRadius: ((LoomHost) -> CGFloat?)?

    static func systemReducesMotion() -> Bool { LoomMotionPreferences.reduceMotion }
    static func systemScreenHeight() -> CGFloat? { LoomScreens.frames.first?.height }

    static let settings = LoomModalTransition.Settings(
        reduceMotion: { LoomModalMorph.reduceMotion() },
        durationScale: { LoomModalMorph.durationScale() },
        snapshot: snapshotImage,
        configureMask: { $0.actions = ["position": NSNull(), "bounds": NSNull(), "path": NSNull()] },
        prepareViews: LoomModalView.prepare,
        makeDelegate: LoomAnimationCompletion.init
    )

    static func displayedBounds(_ host: LoomHost) -> CGRect {
        host.appKitView.map(LoomModalTransition.displayedBounds) ?? host.bounds
    }

    public static func controlImage(_ host: LoomHost) -> CGImage? {
        ModalMorphCapture.controlImage(isAttached: host.attachedBounds != nil, size: host.bounds.size, hasChildren: !host.childHosts.isEmpty, contents: {
            picture(host.hostLayer?.contents)
        }, capture: { controlImage(host, rect: displayedBounds(host)) })
    }

    public static func controlImage(_ host: LoomHost, rect: CGRect) -> CGImage? {
        guard let view = host.appKitView else { return nil }
        return ModalMorphCapture.request(rect: rect, windowNumber: view.window?.windowNumber) { rect in
            view.window?.convertToScreen(view.convert(rect, to: nil)) ?? rect
        }.flatMap(image)
    }

    static func picture(_ contents: Any?) -> CGImage? {
        guard let contents, CFGetTypeID(contents as CFTypeRef) == CGImage.typeID else { return nil }
        return (contents as! CGImage)
    }

    public static func snapshotImage(_ host: LoomHost) -> CGImage? {
        ModalMorphCapture.snapshot(size: host.bounds.size, cached: {
            host.appKitView?.layoutSubtreeIfNeeded()
            return host.displayedImage()
        }, isBlank: isMostlyBlank, rendered: { renderToImage(host) })
    }

    private static func renderToImage(_ host: LoomHost) -> CGImage? {
        guard let layer = host.hostLayer else { return nil }
        let scale = host.hostScale ?? 2
        guard let (width, height) = LoomModalMorphGeometry.snapshotPixelSize(boundsSize: host.bounds.size, scale: scale),
              let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
            return nil
        }
        forceLayerDisplay(host)
        ctx.translateBy(x: 0, y: CGFloat(height))
        ctx.scaleBy(x: scale, y: -scale)
        layer.render(in: ctx)
        return ctx.makeImage()
    }

    private static func forceLayerDisplay(_ host: LoomHost) {
        host.hostLayer?.setNeedsDisplay()
        host.hostLayer?.displayIfNeeded()
        for child in host.childHosts { forceLayerDisplay(child) }
    }

    public static func controlShape(_ host: LoomHost, coverageRatio: CGFloat = 0.7) -> (radius: CGFloat, corners: CACornerMask) {
        LoomModalMorphGeometry.controlShape(
            root: host,
            allCorners: allCorners,
            coverageRatio: coverageRatio,
            boundsSize: { $0.bounds.size },
            overrideRadius: { roundedCornerRadius?($0) },
            providedShape: { ($0 as? LoomMorphCornerProviding).map { ($0.morphCornerRadius, $0.morphCorners) } },
            layerCornerRadius: { $0.hostLayer?.cornerRadius ?? 0 },
            children: { $0.childHosts }
        )
    }
}

private extension LoomHost {
    var attachedBounds: CGRect? {
        guard let view = appKitView, view.window != nil else { return nil }
        return view.bounds
    }
}
