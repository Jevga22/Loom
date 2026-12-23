import AppKit
import LoomCore

final class LoomSearchFieldControl: LoomNativeTextInput, LoomHostFramedControl {
    private typealias Key = LoomSearchStyleKey<CGColor>

    let search: LoomSearchField
    let view: NSView
    private let changed: (Value) -> Void
    private var binding = LoomSearchFieldBinding()
    private var key: Key?
    var onSubmit: ((String) -> Void)?
    var onFocus: ((_ focused: Bool, _ responder: Bool, _ animated: Bool) -> Void)?
    private var border: (width: CGFloat, color: CGColor?) = (0, nil)
    private var submits = false

    var responder: NSResponder? { search.makeInput() }

    init(_ element: Element, theme: LoomTheme, changed: @escaping (Value) -> Void) {
        self.changed = changed
        let key = LoomSearchFieldControl.key(element, theme)
        search = LoomSearchField(frame: .zero, style: LoomSearchFieldControl.style(key, theme))
        search.bareInsets = LoomSearchFieldControl.bareInsets(element)
        _ = search.makeInput()
        guard let scroll = search.scroll else { preconditionFailure("search field has no text view") }
        view = scroll
        self.key = key
        search.onText = { [weak self] text in self?.report(text) }
        search.onState = { [weak self] state, _, animated in
            guard let self else { return }
            if state == .none { self.report("") }
            self.onFocus?(state == .focus, self.search.isResponder, animated)
        }
        search.onResponder = { [weak self] responder in
            guard let self else { return }
            self.onFocus?(self.search.state == .focus, responder, true)
        }
        search.onCommand = { [weak self] selector in
            guard let self, self.submits, selector == #selector(NSResponder.insertNewline(_:)), let onSubmit = self.onSubmit else { return false }
            onSubmit(self.search.query)
            return true
        }
        submits = element.style.onTap != nil
    }

    private func report(_ text: String) {
        if binding.edited(text) { changed(.string(text)) }
    }

    func update(_ element: Element, theme: LoomTheme, animated: Bool) {
        submits = element.style.onTap != nil
        let key = LoomSearchFieldControl.key(element, theme)
        if key != self.key {
            self.key = key
            search.style = LoomSearchFieldControl.style(key, theme)
        }
        let bare = LoomSearchFieldControl.bareInsets(element)
        if bare?.left != search.bareInsets?.left || bare?.right != search.bareInsets?.right || (bare == nil) != (search.bareInsets == nil) { search.bareInsets = bare }
        let width = LoomSearchFieldGeometry.borderWidth(isBare: bare != nil, width: element.style.borderWidth)
        let color = width > 0 ? theme.colorOrNil(element.style.borderColor) : nil
        if width != border.width || color != border.color {
            border = (width, color)
            search.layer.borderWidth = color == nil ? 0 : width
            search.layer.borderColor = color
        }
        let text = element.style.text
        if text != binding.text {
            let received = binding.received(text, fieldText: search.query, state: search.state, isResponder: search.isResponder)
            if received.replaces { search.setString(text) }
            if received.closes { search.change(state: .none, animated: animated) }
        }
        search.isEnabled = !element.style.disabled
        if search.isLoading != element.style.loading { search.isLoading = element.style.loading }
    }

    func slotChanged(_ frame: CGRect) {
        search.frame = frame
    }

    func shake() {}

    static func bareInsets(_ e: Element) -> NSEdgeInsets? {
        let padding = e.style.padding
        return LoomSearchFieldGeometry.bareInsets(stripWheel: e.style.stripWheel, leading: padding.leading, trailing: padding.trailing).map {
            NSEdgeInsets(top: $0.top, left: $0.left, bottom: $0.bottom, right: $0.right)
        }
    }

    private static func key(_ e: Element, _ theme: LoomTheme) -> Key {
        Key(background: theme.color(e.style.background, default: "surface"), text: theme.color(e.style.foreground, default: "text"),
            placeholder: theme.color(nil, default: "secondary"), icon: theme.colors["grayIcon"], tint: theme.colorOrNil(e.style.tint), isDark: theme.isDark, title: e.style.placeholder)
    }

    private static func style(_ key: Key, _ theme: LoomTheme) -> LoomSearchField.Style {
        let iconColor = key.icon ?? key.placeholder
        let imageScale = theme.resolvedImageScale(fallback: 2)
        let themeImage = theme.images?("icon.searchField")
        let searchImage = key.tint.map { tint in themeImage.flatMap { recolor($0, tint) } ?? glyph(clear: false, color: tint, scale: imageScale) } ?? themeImage ?? glyph(clear: false, color: iconColor, scale: imageScale)
        let clearImage = theme.images?("icon.searchClear") ?? glyph(clear: true, color: iconColor, scale: imageScale)
        return LoomSearchField.Style(background: key.background, searchImage: searchImage, clearImage: clearImage, placeholder: key.title,
                                    textColor: key.text, placeholderColor: key.tint ?? key.placeholder, imageScale: imageScale)
    }

    private static func recolor(_ image: CGImage, _ color: CGColor) -> CGImage? {
        let rect = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        guard let ctx = LoomRasterSpace.context(width: image.width, height: image.height) else { return nil }
        ctx.draw(image, in: rect)
        ctx.setBlendMode(.sourceIn)
        ctx.setFillColor(color)
        ctx.fill(rect)
        return ctx.makeImage()
    }

    private static func glyph(clear: Bool, color: CGColor, scale: CGFloat) -> CGImage {
        let metrics = LoomSearchFieldGeometry.glyphMetrics(clear: clear, scale: scale)
        let factor = metrics.factor
        let pixelSide = metrics.pixelSide
        guard let ctx = LoomRasterSpace.context(width: pixelSide, height: pixelSide) else {
            preconditionFailure("failed to allocate bitmap context for search glyph")
        }
        ctx.scaleBy(x: factor, y: factor)
        ctx.setStrokeColor(color)
        ctx.setFillColor(color)
        ctx.setLineCap(.round)
        if clear {
            ctx.fillEllipse(in: CGRect(x: 1, y: 1, width: 14, height: 14))
            ctx.setBlendMode(.clear)
            ctx.setLineWidth(metrics.lineWidth)
            ctx.move(to: CGPoint(x: 5.5, y: 5.5)); ctx.addLine(to: CGPoint(x: 10.5, y: 10.5))
            ctx.move(to: CGPoint(x: 10.5, y: 5.5)); ctx.addLine(to: CGPoint(x: 5.5, y: 10.5))
            ctx.strokePath()
        } else {
            ctx.setLineWidth(metrics.lineWidth)
            ctx.strokeEllipse(in: CGRect(x: 4, y: 7, width: 9, height: 9))
            ctx.move(to: CGPoint(x: 11.5, y: 8.5)); ctx.addLine(to: CGPoint(x: 15.5, y: 4.5))
            ctx.strokePath()
        }
        guard let rendered = ctx.makeImage() else {
            preconditionFailure("failed to render search glyph")
        }
        return rendered
    }
}
