#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import HostInput
import PlatformServices

enum HostMovieJoin {
    private static let running = HostReplies<Double>()

    static func start(_ paths: [String], range: Range<Double>?, to path: String, completion: @escaping (Double?) -> Void) -> PlatformObservation {
        let id = running.add { completion($0 > 0 ? $0 : nil) }
        guard (paths + [path]).allSatisfy({ !$0.utf8.contains(0) && !$0.utf8.contains(10) }),
              loom_movie_join(id, paths.joined(separator: "\n"), path, range?.lowerBound ?? 0, range?.upperBound ?? .infinity, { HostMovieJoin.running.answer($0, $1) }) else {
            running.answer(id, 0)
            return PlatformBlockObservation {}
        }
        return PlatformBlockObservation { loom_movie_join_stop(id) }
    }
}
#endif
