import Foundation
import LoomCore

extension LoomView {
    func isAttached(_ e: Element) -> Bool {
        LoomLazyAnchor.isAttached(e, in: runtime)
    }
}
