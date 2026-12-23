import Foundation
import LoomCore

public struct LoomRadialProgressProps: Equatable {
    public var kind: String
    public var progress: Double
    public var force: Bool
    public var icon: String
    public var cancelIcon: LoomPixelImage?
    public var background: LoomColor?
    public var foreground: LoomColor
    public var lineWidth: CGFloat
    public var twist: Bool
    public var clockwise: Bool
    public var cutout: Bool
    public var iconOffset: CGPoint
    public var badge: CGRect?
    public var imageScale: CGFloat

    public init(kind: String = "none", progress: Double = 0, force: Bool = false, icon: String = "", cancelIcon: LoomPixelImage? = nil, background: LoomColor? = nil, foreground: LoomColor, lineWidth: CGFloat = 2, twist: Bool = true, clockwise: Bool = true, cutout: Bool = false, iconOffset: CGPoint = .zero, badge: CGRect? = nil, imageScale: CGFloat = 2) {
        self.kind = kind
        self.progress = progress
        self.force = force
        self.icon = icon
        self.cancelIcon = cancelIcon
        self.background = background
        self.foreground = foreground
        self.lineWidth = lineWidth
        self.twist = twist
        self.clockwise = clockwise
        self.cutout = cutout
        self.iconOffset = iconOffset
        self.badge = badge
        self.imageScale = imageScale
    }
}
