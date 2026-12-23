import Foundation
import LoomCore

struct LoomSplitDocumentState<Wallpaper: Equatable>: Equatable {
    static var backdropCover: CGFloat { 100_000 }

    let slots: [String]
    let handle: CGRect?
    let backdropX: CGFloat?
    let backdropAlpha: CGFloat
    let trailing: Bool
    let wallpaper: Wallpaper?
    let wallpaperPhase: Int
    let wallpaperInverted: Bool

    init(slots: [String], handle: CGRect?, backdrop: CGRect?, backdropAlpha: @autoclosure () -> CGFloat, width: CGFloat, trailing: Bool,
         wallpaper: Wallpaper?, wallpaperPhase: Int, wallpaperInverted: Bool) {
        self.slots = slots
        self.handle = handle.flatMap { $0.width > 0 && $0.height > 0 ? $0 : nil }
        backdropX = backdrop.map { $0.maxX >= width ? $0.minX : $0.maxX - Self.backdropCover }
        self.backdropAlpha = backdrop == nil ? 0 : backdropAlpha()
        self.trailing = trailing
        self.wallpaper = wallpaper
        self.wallpaperPhase = wallpaperPhase
        self.wallpaperInverted = wallpaperInverted
    }

    static func pane(_ slot: String, at index: Int) -> Value {
        .record(["slot": .string(slot), "z": .int(-index)])
    }

    func value(panes: [Value]) -> Value {
        var record: [String: Value] = ["panes": .list(panes), "handle": handle.map(Self.rect) ?? .null, "backdrop": .null, "trailing": .bool(trailing)]
        if wallpaper != nil { record["wallpaper"] = .record(["phase": .int(wallpaperPhase), "invert": .bool(wallpaperInverted)]) }
        if let backdropX {
            record["backdrop"] = .record(["x": .double(Double(backdropX)), "cover": .double(Double(Self.backdropCover)), "alpha": .double(Double(backdropAlpha))])
        }
        return .record(record)
    }

    private static func rect(_ rect: CGRect) -> Value {
        .list([.double(Double(rect.minX)), .double(Double(rect.minY)), .double(Double(rect.width)), .double(Double(rect.height))])
    }
}
