public enum LoomTextPress {
    public enum Unit: UInt8 { case character, word, paragraph, whole }

    public static func unit(clicks: Int, selectsWhole: Bool) -> Unit {
        clicks < 2 ? .character : clicks == 3 ? .paragraph : selectsWhole ? .whole : .word
    }

    public static func extended(_ range: Range<Int>, to index: Int) -> Range<Int> {
        index < 0 ? range : min(range.lowerBound, index)..<max(range.upperBound, index)
    }
}
