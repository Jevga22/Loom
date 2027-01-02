import Foundation

public enum LoomScrollIndicator {
    public struct Style: Equatable {
        public var width: CGFloat, radius: CGFloat, inset: CGFloat, day: LoomColor?, night: LoomColor?, dayParts: [LoomColor?], nightParts: [LoomColor?]
        public var top: CGFloat?, bottom: CGFloat?, hoverWidth: CGFloat?, hold: TimeInterval?, fade: TimeInterval?

        public init(width: CGFloat, radius: CGFloat, inset: CGFloat, day: LoomColor?, night: LoomColor?,
                    top: CGFloat? = nil, bottom: CGFloat? = nil, hoverWidth: CGFloat? = nil, hold: TimeInterval? = nil, fade: TimeInterval? = nil, dayParts: [LoomColor?] = [], nightParts: [LoomColor?] = []) {
            (self.width, self.radius, self.inset, self.day, self.night, self.dayParts, self.nightParts) = (width, radius, inset, day, night, dayParts, nightParts)
            (self.top, self.bottom, self.hoverWidth, self.hold, self.fade) = (top, bottom, hoverWidth, hold, fade)
        }
    }

    public static var style: Style?

    public static func color(dark: Bool, style: Style?) -> LoomColor? { dark ? style?.night : style?.day }
    public static func holdTime(style: Style?) -> TimeInterval { style?.hold ?? LoomScroller.hold }
    public static func fadeTime(style: Style?) -> TimeInterval { style?.fade ?? LoomScroller.fade }

    package static func pageStyle(dark: Bool) -> Value? {
        style.map { style in
            let inks = ([color(dark: dark, style: style)] + (dark ? style.nightParts : style.dayParts)).map { $0?.srgbComponents.map { Value.list([$0.x, $0.y, $0.z, $0.w].map(Value.double)) } ?? .null }
            let geometry: [CGFloat?] = [style.width, style.hoverWidth, style.inset, style.radius, style.top, style.bottom]
            return .list(geometry.map { $0.map { Value.double(Double($0)) } ?? .null } + [.double(holdTime(style: style)), .double(fadeTime(style: style))] + inks)
        }
    }
}
