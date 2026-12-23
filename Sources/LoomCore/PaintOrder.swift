extension Element {
    public static func stackedByDepth(_ children: [Element]) -> [Element] {
        guard children.contains(where: { $0.style.zIndex != 0 }) else { return children }
        return children.enumerated().sorted { ($0.element.style.zIndex, $0.offset) < ($1.element.style.zIndex, $1.offset) }.map(\.element)
    }
}
