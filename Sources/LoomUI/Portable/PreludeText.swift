import Foundation
import LoomCore

public final class LoomPreludeText {
    private let lock = NSLock()
    private var stored: Data
    private var packed = false
    private var digests: [String: String] = [:]
    public let byteCount: Int

    public init(_ text: String) {
        stored = Data(text.utf8)
        byteCount = stored.count
    }

    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }

    public var text: String {
        String(decoding: bytes, as: UTF8.self)
    }

    var bytes: Data {
        #if canImport(Darwin)
        let (data, isPacked) = locked { (stored, packed) }
        guard isPacked else { return data }
        if #available(macOS 10.15, *), let raw = try? (data as NSData).decompressed(using: .lzfse) as Data, raw.count == byteCount {
            return raw
        }
        return Data()
        #else
        return locked { stored }
        #endif
    }

    public var isPacked: Bool { locked { packed } }

    public var residentBytes: Int { locked { stored.count } }

    public func digest(after tag: String) -> String {
        if let known = locked({ digests[tag] }) { return known }
        let made = LoomSHA256.digest(Array(tag.utf8) + bytes).map { String(format: "%02x", $0) }.joined()
        locked { digests[tag] = made }
        return made
    }

    public func pack() {
        #if canImport(Darwin)
        guard #available(macOS 10.15, *) else { return }
        let data: Data? = locked { packed ? nil : stored }
        guard let data, let compact = try? (data as NSData).compressed(using: .lzfse) as Data, compact.count < data.count,
              (try? (compact as NSData).decompressed(using: .lzfse) as Data) == data else { return }
        locked {
            guard !packed else { return }
            stored = compact
            packed = true
        }
        #endif
    }
}
