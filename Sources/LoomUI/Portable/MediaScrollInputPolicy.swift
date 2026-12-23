enum LoomMediaScrollInputPolicy {
    static func hitTarget<Target>(_ target: Target?, redirect: (Target) -> Target?) -> Target? {
        guard let target else { return nil }
        return redirect(target) ?? target
    }

    static func forwardsWheel<Window>(
        in window: Window?,
        applyExternalScroll: () -> Bool,
        isLiveSwiping: (Window) -> Bool
    ) -> Bool {
        guard let window else { return true }
        return !applyExternalScroll() && !isLiveSwiping(window)
    }
}
