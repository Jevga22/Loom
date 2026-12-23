import Foundation

enum LoomWallpaperStep: Equatable {
    case cutOut(CGRect)
    case color
    case mesh(CGRect, pixels: CGSize)
    case ramp(angle: CGFloat, reversed: Bool)
    case picture(CGRect, softLight: CGFloat?, flipped: Bool)

    static func background(_ picture: CGSize, colors: Int, intensity: Int32?, rotation: Int32?, isDark: Bool, in size: CGSize) -> [LoomWallpaperStep] {
        let frame = LoomWallpaperBackground.centered(LoomWallpaperBackground.filling(size, with: picture), in: size)
        guard colors > 0 else { return [.picture(frame, softLight: nil, flipped: true)] }
        let fill: LoomWallpaperStep
        switch colors {
        case 1: fill = .color
        case 2: fill = .ramp(angle: angle(rotation), reversed: false)
        default: fill = .mesh(LoomWallpaperBackground.centered(CGSize(width: 500, height: 500), in: size), pixels: meshPixels(CGSize(width: 200, height: 100)))
        }
        if isDark { return [.cutOut(frame), fill, .picture(frame, softLight: nil, flipped: false)] }
        return [fill, .picture(frame, softLight: CGFloat(abs(intensity ?? 50)) / 100, flipped: false)]
    }

    static func gradient(colors: Int, rotation: Int32?, in size: CGSize) -> [LoomWallpaperStep] {
        guard colors > 2 else { return [.ramp(angle: angle(rotation), reversed: true)] }
        return [.mesh(CGRect(origin: .zero, size: size), pixels: meshPixels(size))]
    }

    private static func meshPixels(_ size: CGSize) -> CGSize {
        LoomWallpaperBackground.fitting(size, in: CGSize(width: 32, height: 32))
    }

    private static func angle(_ rotation: Int32?) -> CGFloat {
        CGFloat(rotation ?? 0) * CGFloat.pi / -180
    }
}
