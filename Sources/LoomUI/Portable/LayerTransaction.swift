#if LOOM_PORTABLE
import LoomCore

enum LoomLayerTransaction {
    static func begin(animated: Bool = true) {}
    static func commit() {}
    static func joinRunLoopCommit() {}
}

enum LoomPlatformScreens {
    static var current: LoomFrameScreen?

    static func observe(_ changed: @escaping () -> Void) -> () -> Void { {} }
}
#endif
