import CLoomBridge
import Foundation

package struct LoomMenuSizing {
    package static let screenMargin: CGFloat = 200
    package let scrolls: Bool, size: CGSize

    package static func widthLimit(screenWidth: CGFloat, minWidth: CGFloat) -> CGFloat? {
        screenWidth.isFinite && screenWidth > 0 && !minWidth.isNaN ? max(minWidth, screenWidth - screenMargin) : nil
    }

    package init(natural: CGSize, minWidth: CGFloat, maxHeight: CGFloat, screenHeight: CGFloat, screenWidth: CGFloat, entries: [LoomMenuEntry]) {
        let limits = entries.compactMap(\.menuHeightLimit).map { Double($0) }
        let result = loom_menu_size(natural.width, natural.height, minWidth, maxHeight, screenWidth, screenHeight, limits, limits.count)
        (size, scrolls) = (CGSize(width: result.width, height: result.height), result.scrolls)
    }
}

public enum LoomMenuSubtree {
    public static let minWidth: CGFloat = 100, clickMaxHeight: CGFloat = 600, hoverMaxHeight: CGFloat = 288
    public static let cornerRadius: CGFloat = 12, submenuAppearScale: CGFloat = 0.55

    package static func replaceSubmenu(_ list: inout [LoomMenuEntry], source: AnyObject, with entries: [LoomMenuEntry]) -> Bool {
        var found = false
        for index in list.indices {
            if list[index].source === source {
                list[index].submenu = entries
                found = true
            } else if !list[index].submenu.isEmpty, replaceSubmenu(&list[index].submenu, source: source, with: entries) {
                found = true
            }
        }
        return found
    }
}
