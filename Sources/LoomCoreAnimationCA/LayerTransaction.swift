import QuartzCore

public enum LoomLayerTransaction {
    public static func begin(animated: Bool = true) {
        CATransaction.begin()
        if !animated { CATransaction.setDisableActions(true) }
    }

    public static func commit() { CATransaction.commit() }
    public static func flush() { CATransaction.flush() }
    public static var actionsDisabled: Bool {
        get { CATransaction.disableActions() }
        set { CATransaction.setDisableActions(newValue) }
    }
    public static func disableActions() { CATransaction.setDisableActions(true) }
    public static func joinRunLoopCommit() { CATransaction.setValue(true, forKey: "loom.frame") }
    public static func onCompletion(_ block: @escaping () -> Void) { CATransaction.setCompletionBlock(block) }

    public static func still(_ changes: () -> Void) {
        begin(animated: false)
        changes()
        commit()
    }
}
