enum ModalInteractionPolicy {
    static func footerHeight(contentBelow: Bool, isClosing: Bool, height: Double, sameAsContent: Bool, isSameOrDetached: Bool) -> Double? {
        guard !contentBelow && !isClosing && height.isFinite && !sameAsContent && isSameOrDetached else { return nil }
        return max(0, height)
    }
}
