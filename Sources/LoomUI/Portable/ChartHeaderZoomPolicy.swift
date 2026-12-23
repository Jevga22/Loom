import Foundation

enum ChartHeaderZoomPolicy {
    enum HeaderRenderAction: Equatable {
        case hideAndClearDeferred
        case renderImmediate
        case scheduleDeferred
    }

    enum TextRole: Equatable {
        case text
        case accent
    }

    struct ZoomOutPolicy: Equatable {
        let visible: Bool
        let resetFrame: Bool
        let glass: Bool
        let textRole: TextRole
        let cornerRadius: CGFloat
    }

    static func headerRenderAction(header: Bool, titleLaidOut: Bool) -> HeaderRenderAction {
        guard header else { return .hideAndClearDeferred }
        return titleLaidOut ? .renderImmediate : .scheduleDeferred
    }

    static func canRunDeferredTitle(error: String, loading: Bool) -> Bool {
        error.isEmpty && !loading
    }

    static func zoomOutCornerRadius(buttonHeight: CGFloat) -> CGFloat {
        buttonHeight / 2
    }

    static func zoomOut(isEffectivelyZoomed: Bool, glass: Bool, buttonHeight: CGFloat) -> ZoomOutPolicy {
        ZoomOutPolicy(visible: isEffectivelyZoomed, resetFrame: !isEffectivelyZoomed, glass: glass,
                      textRole: glass ? .text : .accent,
                      cornerRadius: zoomOutCornerRadius(buttonHeight: buttonHeight))
    }
}
