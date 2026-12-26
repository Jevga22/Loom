#if DEBUG
import Foundation

final class LoomSourceEvents {
    #if canImport(CoreServices)
    private final class Context {
        let changed: ([String], Bool) -> Void
        init(_ changed: @escaping ([String], Bool) -> Void) { self.changed = changed }
    }

    private static let key = DispatchSpecificKey<Context>()
    private let stream: FSEventStreamRef

    init?(_ directories: [String], on queue: DispatchQueue, _ changed: @escaping ([String], Bool) -> Void) {
        guard !directories.isEmpty else { return nil }
        queue.setSpecific(key: Self.key, value: Context(changed))
        let callback: FSEventStreamCallback = { _, _, count, paths, flags, _ in
            guard let context = DispatchQueue.getSpecific(key: LoomSourceEvents.key), let paths = unsafeBitCast(paths, to: CFArray.self) as? [String] else { return }
            context.changed(paths, (0 ..< count).contains { flags[$0] & FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs) != 0 })
        }
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer)
        guard let stream = FSEventStreamCreate(nil, callback, nil, directories as CFArray, UInt64(kFSEventStreamEventIdSinceNow), 0.04, flags) else { return nil }
        self.stream = stream
        FSEventStreamSetDispatchQueue(stream, queue)
        guard FSEventStreamStart(stream) else { return nil }
    }

    deinit {
        FSEventStreamStop(stream)
        FSEventStreamInvalidate(stream)
        FSEventStreamRelease(stream)
    }
    #else
    init?(_ directories: [String], on queue: DispatchQueue, _ changed: @escaping ([String], Bool) -> Void) { nil }
    #endif
}
#endif
