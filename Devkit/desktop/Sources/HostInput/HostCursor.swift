import CLoomHost
import PlatformServices

public final class HostCursor: PlatformCursor {
    private let base: PlatformCursor

    public init(over base: PlatformCursor) { self.base = base }

    public func set(_ shape: PlatformCursorShape) { loom_cursor_set(Self.kind(shape)) }
    public func push(_ shape: PlatformCursorShape) { loom_cursor_push(Self.kind(shape)) }
    public func pop() { loom_cursor_pop() }
    public func hide() { base.hide() }
    public func unhide() { base.unhide() }

    static func kind(_ shape: PlatformCursorShape) -> UInt32 {
        let kind = switch shape {
        case .arrow: LOOM_CURSOR_ARROW
        case .pointingHand: LOOM_CURSOR_POINTING_HAND
        case .iBeam: LOOM_CURSOR_I_BEAM
        case .openHand: LOOM_CURSOR_OPEN_HAND
        case .closedHand: LOOM_CURSOR_CLOSED_HAND
        case .crosshair: LOOM_CURSOR_CROSSHAIR
        case .operationNotAllowed: LOOM_CURSOR_NOT_ALLOWED
        case .dragCopy: LOOM_CURSOR_DRAG_COPY
        case .contextualMenu: LOOM_CURSOR_CONTEXTUAL_MENU
        case .resizeLeftRight, .frameResize(.left), .frameResize(.right): LOOM_CURSOR_RESIZE_LEFT_RIGHT
        case .resizeUpDown, .frameResize(.top), .frameResize(.bottom): LOOM_CURSOR_RESIZE_UP_DOWN
        case .frameResize(.topLeft), .frameResize(.bottomRight): LOOM_CURSOR_RESIZE_NWSE
        case .frameResize(.topRight), .frameResize(.bottomLeft): LOOM_CURSOR_RESIZE_NESW
        }
        return UInt32(kind)
    }
}
