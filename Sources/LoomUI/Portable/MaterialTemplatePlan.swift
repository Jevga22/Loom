import Foundation
import LoomGeometry

public enum LoomMaterialTemplatePlan {
    public static let side: CGFloat = 64
    public static let keptFilters: Set<String> = ["gaussianBlur", "colorSaturate"]

    public static let appearanceBasedRaw = 0
    public static let lightRaw = 1
    public static let darkRaw = 2
    public static let ultraDarkRaw = 9

    public static func materialRawValue(
        named name: String,
        hudWindowRaw: Int?,
        titlebarRaw: Int,
        menuRaw: Int,
        popoverRaw: Int,
        selectionRaw: Int
    ) -> Int? {
        switch name {
        case "window": return appearanceBasedRaw
        case "light": return lightRaw
        case "ultraDark": return ultraDarkRaw
        case "dark": return darkRaw
        case "hudWindow": return hudWindowRaw
        case "titlebar": return titlebarRaw
        case "menu": return menuRaw
        case "popover": return popoverRaw
        case "selection": return selectionRaw
        default: return nil
        }
    }

    public static func isFull(material: Int, menuRaw: Int, selectionRaw: Int) -> Bool {
        material == lightRaw || material == ultraDarkRaw || material == darkRaw || material == menuRaw || material == selectionRaw
    }

    public static func keepsWholeView(inactive: Bool, behindWindow: Bool, isFull: Bool) -> Bool {
        inactive || behindWindow || isFull
    }

    public static func unpremultipliedOpaqueSRGB(r: UInt8, g: UInt8, b: UInt8, a: UInt8) -> (red: CGFloat, green: CGFloat, blue: CGFloat, alpha: CGFloat)? {
        let alpha = CGFloat(a) / 255
        guard alpha > 0 else { return nil }
        return (CGFloat(r) / 255 / alpha, CGFloat(g) / 255 / alpha, CGFloat(b) / 255 / alpha, 1)
    }

    public enum CloneFallback: Equatable {
        case exact
        case activeVariant
        case withinWindowVariant
    }

    public static func cloneAttempts(inactive: Bool, behindWindow: Bool) -> [CloneFallback] {
        var attempts: [CloneFallback] = [.exact]
        if inactive { attempts.append(.activeVariant) }
        if behindWindow { attempts.append(.withinWindowVariant) }
        return attempts
    }
}
