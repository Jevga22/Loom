import Foundation
import LoomCore

final class LoomDocumentModalImageStore<Image> {
    var images: [String: Image] = [:]
    var base: ((String) -> Image?)?

    func image(named name: String) -> Image? {
        images[name] ?? base?(name)
    }
}

enum LoomDocumentModalViewPolicy {
    static func passesThrough(redirectsMouse: Bool, hitsChrome: Bool) -> Bool {
        redirectsMouse && hitsChrome
    }

    static func blocksScroll(redirectsMouse: Bool) -> Bool {
        !redirectsMouse
    }

    static func resizeStateValues(size: CGSize) -> [(String, Value)] {
        [("bw", .double(Double(size.width))), ("bh", .double(Double(size.height)))]
    }
}
