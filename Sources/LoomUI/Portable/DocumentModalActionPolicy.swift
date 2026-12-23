import Foundation
import LoomCore

public struct LoomDocumentModalBindingConfig: Equatable {
    public let any: Bool
    public let escape: Bool
    public let enter: Bool
    public let pointer: Bool
    public let responder: Bool

    public init(_ record: LoomRecord) {
        any = record["any"] == .bool(true)
        escape = record["escape"] == .bool(true)
        enter = record["enter"] == .bool(true)
        pointer = record["pointer"] == .bool(true)
        responder = record["responder"] == .bool(true)
    }

    public func enabled(_ event: String) -> Bool {
        switch event {
        case "any": return any
        case "escape": return escape
        case "enter": return enter
        case "pointer": return pointer
        case "responder": return responder
        default: return false
        }
    }

    public func fallback(for event: String) -> LoomDocumentModal.KeyResult {
        switch event {
        case "any", "pointer": return .rejected
        default: return .invokeNext
        }
    }
}

public enum LoomDocumentModalSizeMode: String, Equatable {
    case measure
    case window
    case clip
    case none

    public init(_ name: String?) {
        self = Self(rawValue: name ?? "") ?? .none
    }

}

public enum LoomDocumentModalDismissKind: Equatable {
    case common
    case noMorph
    case noneDelayed(CGFloat)
    case animateBackground
    case scaleToRect
    case scaleLayerToRect
}

public enum LoomDocumentModalDismissAction: Equatable {
    public enum Background: Equatable {
        case delayed(CGFloat)
        case common(Double?)
    }

    public enum Flight: Equatable {
        case none
        case scaleView
        case scaleLayer
    }

    case cancelLiveMorph(Background, Flight)
    case animate(Background, Flight)

    public static func decide(isLiveLandingSource: Bool, heldRegionLands: Bool, dismissal: LoomDocumentModalDismissKind, layerMotion: Double?) -> Self {
        let background: Background
        if case let .noneDelayed(duration) = dismissal {
            background = .delayed(duration)
        } else {
            background = .common(layerMotion)
        }
        let flight: Flight
        switch dismissal {
        case .scaleToRect: flight = .scaleView
        case .scaleLayerToRect: flight = .scaleLayer
        default: flight = .none
        }
        return isLiveLandingSource || heldRegionLands ? .cancelLiveMorph(background, flight) : .animate(background, flight)
    }

    public static func shouldFlyLayer(oldRect: CGRect) -> Bool {
        !oldRect.isEmpty
    }
}

public enum LoomDocumentModalHoldVisibility: Equatable {
    case hideView(restoreHidden: Bool)
    case zeroOpacity(restoreOpacity: Float?)

    public static func decide(hostsVisualEffect: Bool, hidden: Bool, opacity: Float?) -> Self {
        hostsVisualEffect ? .hideView(restoreHidden: hidden) : .zeroOpacity(restoreOpacity: opacity)
    }
}
