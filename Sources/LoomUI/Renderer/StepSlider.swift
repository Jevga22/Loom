import Foundation
import LoomCore

extension Screen {
    public func reportSteps() {
        if drawsRustPage && document.has(.stepSlider) { hostedPointer([[.int(11)]], at: .zero, modifiers: 0) }
        for child in nestedScreens { child.reportSteps() }
    }
}
