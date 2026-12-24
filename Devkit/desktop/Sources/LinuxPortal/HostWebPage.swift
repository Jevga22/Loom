import CLoomHost
import Foundation
import PlatformServices

public protocol HostWebPane: PlatformHost {
    var page: HostWebPage? { get set }
}

public final class HostWebPage {
    private struct Place: Equatable {
        let width: Int
        let height: Int
        let scale: Double
    }

    private static let step = 40.0

    public private(set) var picture: UInt32?
    public private(set) var cursor: UInt32 = 0
    private(set) var id: UInt32 = 0
    let pane: HostWebPane?
    var handler: (String, [String: Any]) -> Void = { _, _ in }
    private var place: Place?
    private var scale = 1.0
    private var heldButton: UInt32?

    init(_ options: [String: Any], pane: HostWebPane?) {
        self.pane = pane
        id = HostWebEngine.shared.open(self, options)
        pane?.page = self
    }

    @discardableResult
    func send(_ action: String, _ values: [String: Any] = [:]) -> Bool { HostWebEngine.shared.send(action, page: id, values) }

    public func show(in _: UInt32, area: CGRect, clip _: CGRect) {
        guard let width = pane?.bounds.width, width > 0 else { return }
        let next = Place(width: Int(area.width.rounded()), height: Int(area.height.rounded()), scale: Double(area.width / width))
        guard next != place, next.width > 0, next.height > 0 else { return }
        place = next
        scale = next.scale
        send("size", ["width": next.width, "height": next.height, "scale": next.scale])
    }

    public func hide() {
        guard place != nil else { return }
        place = nil
        send("hide")
    }

    public func sizeChanged() { handler("resized", [:]) }

    func draw() {
        let shown = picture ?? loom_image_create()
        picture = shown
        if loom_webkit_show(id, shown) { loom_host_redraw() }
        send("shown")
    }

    func receive(_ event: String, _ values: [String: Any]) {
        switch event {
        case "cursor": cursor = ["link": 1, "text": 2][values["shape"] as? String ?? ""] ?? 0
        case "copied": loom_host_copy(values["text"] as? String ?? "")
        default: handler(event, values)
        }
    }

    public func mouse(_ kind: UInt32, at point: CGPoint, button: UInt32, clicks: UInt32, modifiers: UInt32) {
        let buttons: [UInt32] = [1, 3, 2, 8]
        if kind == 1 { heldButton = Int(button) < buttons.count ? buttons[Int(button)] : 1 }
        var values: [String: Any] = ["kind": Int(kind), "x": Double(point.x) * scale, "y": Double(point.y) * scale, "clicks": Int(clicks), "modifiers": Int(modifiers & 15)]
        values["button"] = Int(heldButton ?? 1)
        values["held"] = heldButton != nil
        send("pointer", values)
        if kind == 2 { heldButton = nil }
    }

    public func scroll(at point: CGPoint, dx: Double, dy: Double, modifiers: UInt32) {
        send("wheel", ["x": Double(point.x) * scale, "y": Double(point.y) * scale, "dx": -dx * scale / Self.step, "dy": -dy * scale / Self.step, "modifiers": Int(modifiers & 15)])
    }

    public func focus(step: Int32 = 0) {
        loom_webkit_focus(id) { page, flags, name, text in
            HostWebEngine.shared.type(page, flags: flags, name: String(cString: name), text: String(cString: text))
        }
        send("focus", ["value": true])
        guard step != 0 else { return }
        for down in [true, false] { send("key", ["key": "tab", "text": "", "modifiers": step < 0 ? 1 : 0, "down": down]) }
    }

    public func unfocus() {
        loom_webkit_focus(id, nil)
        send("focus", ["value": false])
    }

    func key(_ name: String, text: String, flags: UInt32) {
        let isDown = flags & 16 != 0
        if flags & 15 == 2, ["c", "v", "x"].contains(name) {
            guard isDown else { return }
            if name != "v" { send("copy", ["cuts": name == "x"]) } else if !text.isEmpty { send("insert", ["text": text]) }
            return
        }
        send("key", ["key": name, "text": text, "modifiers": Int(flags & 15), "down": isDown])
    }

    func end() { handler("crashed", [:]) }

    func close() {
        guard id != 0 else { return }
        handler = { _, _ in }
        HostWebEngine.shared.close(id)
        id = 0
        pane?.page = nil
        pane?.removeFromSuperview()
        if let picture { loom_image_close(picture) }
        picture = nil
    }
}
