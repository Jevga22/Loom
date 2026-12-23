import Foundation

public enum LoomWheelGuard {
    public static func guards(_ top: Element?, by flag: (Element) -> Bool) -> Bool {
        var element = top
        while let e = element {
            if flag(e) { return true }
            element = e.parent
        }
        return false
    }

    public static func holdsPages(under top: Element?) -> Bool {
        guards(top) { $0.style.blocksPaging }
    }
}
