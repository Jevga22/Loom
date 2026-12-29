import CLoomBridge
import Foundation
import LoomBridge

public struct LoomSurfaceMenuSettings: Sendable {
    public var rowHeight: Double?
    public var rowInset: CGSize?

    public init() {}
}

private extension LoomMenuMotionRect {
    init(_ rect: CGRect) {
        self.init(origin: .init(x: rect.origin.x, y: rect.origin.y), size: .init(width: rect.width, height: rect.height))
    }
}

public struct LoomSurfaceMenu: Sendable {
    public struct Morph: Sendable {
        public struct Settings: Sendable {
            public let lensBlurRadius: Double
        }
        public let settings: Settings
    }

    private var object: LoomBridgeObject?
    private var status = LoomMenuMotionStatus(time: 0, presented: false, atRest: true)
    public let morph: Morph
    public var isPresented: Bool { status.presented }
    public var time: Double { status.time }
    public var isAtRest: Bool { status.atRest }
    public var frame: LoomMenuMotionMenuFrame { read(loom_surface_menu_frame) }

    public init(source: CGRect, destination: CGRect, destinationRadius: Double, rowCount: Int, reducesMotion: Bool = false,
                settings: LoomSurfaceMenuSettings = LoomSurfaceMenuSettings()) {
        let inset = settings.rowInset ?? CGSize(width: CGFloat.nan, height: CGFloat.nan)
        let initial = loom_surface_menu(.init(source), .init(destination), destinationRadius, rowCount, reducesMotion,
                                        settings.rowHeight ?? .nan, .init(width: inset.width, height: inset.height))
        object = try? LoomBridgeObject(initial.object)
        morph = Morph(settings: .init(lensBlurRadius: initial.lensBlurRadius))
    }

    private func read<T>(_ action: (UInt64) -> T) -> T {
        withExtendedLifetime(object) { action(object?.id ?? 0) }
    }

    private mutating func update(presented: Bool, delta: Double = 0) {
        if !isKnownUniquelyReferenced(&object) {
            object = try? LoomBridgeObject(read(loom_surface_menu_copy))
        }
        status = read { loom_surface_menu_step($0, presented, delta) }
    }

    public mutating func open() { update(presented: true) }
    public mutating func dismiss() { update(presented: false) }
    public mutating func advance(by delta: Double) { update(presented: isPresented, delta: delta) }
}
