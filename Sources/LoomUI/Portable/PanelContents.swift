import Foundation

public enum LoomPanelContents {
    public static let changed = Notification.Name("LoomPanelContentsChanged")
    private static var watchers = 0
    private static var scheduled = false

    public static func watch() {
        watchers += 1
    }

    public static func unwatch() {
        watchers = max(0, watchers - 1)
    }

    static func contentsChanged() {
        guard watchers > 0, !scheduled else { return }
        scheduled = true
        DispatchQueue.main.async {
            scheduled = false
            NotificationCenter.default.post(name: changed, object: nil)
        }
    }
}
