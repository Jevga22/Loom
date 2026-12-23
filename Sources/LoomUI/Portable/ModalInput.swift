import Foundation
import LoomCore

enum ModalKeyResponse: Equatable {
    case pass
    case dismiss
    case handled
    case escape

    init(_ code: UInt16, receives: Bool, dismissesOnAnyKey: Bool, composing: @autoclosure () -> Bool, handledByPopover: @autoclosure () -> Bool) {
        if !receives {
            self = .pass
        } else if dismissesOnAnyKey {
            self = .dismiss
        } else if composing() {
            self = .pass
        } else if handledByPopover() {
            self = .handled
        } else {
            self = LoomDocumentModal.Input(keyCode: code) == .escape ? .escape : .pass
        }
    }

    var consumesKey: Bool { self == .handled || self == .escape }
}

struct ModalOutsidePress {
    private var began = false

    mutating func begin(_ accepts: Bool, at point: CGPoint, bounds: CGRect, container: CGRect) {
        began = accepts && bounds.contains(point) && !container.contains(point)
    }

    mutating func end(at point: CGPoint, bounds: CGRect, container: CGRect) -> Bool {
        defer { began = false }
        return began && bounds.contains(point) && !container.contains(point)
    }
}

protocol ModalInputHandlers {
    var any: (() -> LoomDocumentModal.KeyResult)? { get }
    var escape: (() -> LoomDocumentModal.KeyResult)? { get }
    var enter: (() -> LoomDocumentModal.KeyResult)? { get }
    var pointer: (() -> LoomDocumentModal.KeyResult)? { get }
    var closingPress: (() -> Void)? { get }
}

extension ModalInputHandlers {
    func consumes(_ input: LoomDocumentModal.Input, composing: @autoclosure () -> Bool) -> Bool {
        if input == .press {
            closingPress?()
            return pointer?() == .invoked
        }
        guard !composing() else { return false }
        let handler = input == .escape ? escape : input == .enter ? enter : self.any
        return handler?() == .invoked
    }
}

extension LoomDocumentModal {
    enum Input: Equatable {
        case press
        case escape
        case enter
        case key

        init(keyCode: UInt16?) {
            guard let keyCode else {
                self = .press
                return
            }
            switch LoomKeyNames.navigation(keyCode) {
            case "escape": self = .escape
            case "return": self = .enter
            default: self = .key
            }
        }

        func reaches(passivePreview: Bool) -> Bool {
            self == .escape || !passivePreview
        }
    }
}
