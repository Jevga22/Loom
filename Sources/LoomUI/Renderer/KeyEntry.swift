import Foundation
import LoomCore

typealias KeyEntry = LoomKeyEntry

extension LoomKeyEntry {
    init(_ e: Element) { self.init(text: e.style.text, markers: e.style.markers) }

    static func holds(_ e: Element) -> Bool { e.kind == .keyEntry }

    static func pointer(_ kind: String, at p: CGPoint, clicks: Int, modifiers: UInt32, wasFocused: Bool) -> Value {
        pointer(kind, at: p, clicks: clicks, shift: modifiers & 1 != 0, wasFocused: wasFocused)
    }
}
