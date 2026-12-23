#if DEBUG
import Foundation

public enum DevInspectorTree {
    public static func frameArray(_ rect: CGRect) -> [Double] {
        func clamp(_ v: CGFloat) -> Double { v.isFinite ? (Double(max(-1_000_000, min(1_000_000, v))) * 10).rounded() / 10 : 0 }
        return [clamp(rect.minX), clamp(rect.minY), clamp(rect.width), clamp(rect.height)]
    }

    static func tree(title: String, bounds: CGRect, screen: String?, depth: Int, items: [[String: Any]], convert: (CGRect) -> CGRect, flags: (String) -> (disabled: Bool, focused: Bool, offscreen: Bool)?) -> [String: Any] {
        var elements: [[String: Any]] = []
        for var item in items {
            if let level = item["depth"] as? Int, level > depth { continue }
            if let frame = item["frame"] as? [Int], frame.count == 4 {
                item["frame"] = frameArray(convert(CGRect(x: frame[0], y: frame[1], width: frame[2], height: frame[3])))
            }
            if let id = item["id"] as? String, let state = flags(id) {
                if state.disabled { item["disabled"] = true }
                if state.focused { item["focused"] = true }
                if state.offscreen { item["offscreen"] = true }
            }
            elements.append(item)
        }
        var out: [String: Any] = [
            "title": title,
            "frame": frameArray(convert(bounds)),
            "elements": elements,
        ]
        if let screen { out["screen"] = screen }
        return out
    }

    static func legacyItem(name: String, depth: Int, frame: CGRect, identifier: String, text: String?, loom: Bool) -> [String: Any] {
        var item: [String: Any] = ["class": name, "depth": depth, "frame": frameArray(frame)]
        if !identifier.isEmpty { item["axid"] = identifier }
        if let text, !text.isEmpty { item["text"] = String(text.prefix(200)) }
        if loom { item["loom"] = true }
        return item
    }
}
#endif
