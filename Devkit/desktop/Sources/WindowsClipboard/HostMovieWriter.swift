#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostMovieWriter: PlatformMovieWriter {
    private static let finishing = HostReplies<Bool>()
    private let id: UInt32

    init?(_ url: URL, _ format: PlatformMovieFormat) {
        guard url.isFileURL, !url.path.utf8.contains(0),
              let host = LoomMovieFormat(width: format.width, height: format.height, look: format.look, soundRate: format.soundRate ?? 0, kilobits: format.videoKilobits ?? 0) else { return nil }
        id = loom_movie_start(url.path, host)
        if id == 0 { return nil }
    }

    deinit { cancel() }

    func append(_ frame: PlatformVideoFrame, at time: PlatformVideoTime) -> PlatformMovieAnswer {
        Self.answer(loom_movie_add_frame(id, frame.planes, frame.planes.count, time.ticks, time.timescale))
    }

    func append(sound: [UInt8]) -> PlatformMovieAnswer { Self.answer(loom_movie_add_sound(id, sound, sound.count)) }

    func finish(at end: PlatformVideoTime, completed: @escaping (Bool) -> Void) {
        let reply = Self.finishing.add { [self] done in withExtendedLifetime(self) { completed(done) } }
        loom_movie_finish(id, end.ticks, end.timescale, reply) { HostMovieWriter.finishing.answer($0, $1) }
    }

    func cancel() { loom_movie_cancel(id) }

    private static func answer(_ value: UInt32) -> PlatformMovieAnswer { value == 0 ? .written : value == 1 ? .skipped : .failed }
}
#endif
