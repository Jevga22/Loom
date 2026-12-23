import Foundation
import LoomCore

final class LoomWeakMemo<Object: AnyObject>: @unchecked Sendable {
    private let lock = NSLock()
    private weak var object: Object?

    func value(_ make: () -> Object?) -> Object? {
        lock.lock()
        defer { lock.unlock() }
        if let object { return object }
        let made = make()
        object = made
        return made
    }

    var isHeld: Bool {
        lock.lock()
        defer { lock.unlock() }
        return object != nil
    }
}

protocol LoomIconPixels: AnyObject {
    var pixelsWide: Int { get }
    var pixelsHigh: Int { get }
}

final class LoomIconImageModel<Mask: LoomIconPixels, Raster: AnyObject>: @unchecked Sendable {
    struct Source {
        let vector: LoomVector
        let scaling: LoomVectorTable.Scaling
        let raster: Raster
    }

    enum Picture {
        case mask(Mask)
        case colored
    }

    private let lock = NSRecursiveLock()
    private(set) var source: Source?
    private var rastered: Set<Int> = []
    private var masks: [Mask] = []

    func start(_ source: Source) { self.source = source }

    func exclusively<Result>(_ body: () -> Result) -> Result {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }

    var scales: [Int] { exclusively { rastered.sorted() } }

    func prepare(scale: Int, draw: (Source) -> Picture?) {
        exclusively {
            guard LoomIconImagePlan.shouldPrepare(scale: scale, rastered: rastered), let source, let picture = draw(source) else { return }
            if case let .mask(mask) = picture { masks.append(mask) }
            rastered.insert(scale)
        }
    }

    func mask(width: Int, height: Int) -> Mask? {
        exclusively {
            let sizes = masks.map { (width: $0.pixelsWide, height: $0.pixelsHigh) }
            return LoomIconImagePlan.matchingMaskIndex(pixelsWide: width, pixelsHigh: height, maskSizes: sizes).map { masks[$0] }
        }
    }
}
