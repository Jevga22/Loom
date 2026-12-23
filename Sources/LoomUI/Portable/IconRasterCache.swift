import Foundation
import LoomCore

public struct LoomIconRasterStatistics: Equatable {
    public var hits: Int
    public var misses: Int
    public var bytes: Int
    public var count: Int
}

final class LoomIconRasterCache<Prepared> {
    private struct Key: Hashable {
        let digest: UInt64
        let width: Int
        let height: Int
        let mask: Bool
    }

    private let lock = NSLock()
    private let images: LoomImageCache<Key>
    private var hits = 0
    private var misses = 0
    private var recent: (digest: UInt64, prepared: Prepared)?

    init(byteLimit: Int, countLimit: Int) {
        images = LoomImageCache(byteLimit: byteLimit, countLimit: countLimit)
    }

    func image(_ vector: LoomVector, width: Int, height: Int, mask: Bool, prepare: () -> Prepared, draw: (Prepared) -> LoomPixelImage?) -> LoomPixelImage? {
        let key = Key(digest: vector.digest, width: width, height: height, mask: mask)
        lock.lock()
        defer { lock.unlock() }
        if let known = images.get(key) {
            hits += 1
            return known
        }
        misses += 1
        let image = draw(prepared(vector.digest, prepare))
        images.set(key, image)
        return image
    }

    private func prepared(_ digest: UInt64, _ prepare: () -> Prepared) -> Prepared {
        if let recent, recent.digest == digest {
            self.recent = nil
            return recent.prepared
        }
        let made = prepare()
        recent = (digest, made)
        return made
    }

    var statistics: LoomIconRasterStatistics {
        lock.lock()
        defer { lock.unlock() }
        return LoomIconRasterStatistics(hits: hits, misses: misses, bytes: images.bytes, count: images.count)
    }

    func removeAll() {
        lock.lock()
        images.removeAll()
        recent = nil
        lock.unlock()
    }
}
