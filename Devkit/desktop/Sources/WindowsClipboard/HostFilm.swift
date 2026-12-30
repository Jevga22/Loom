#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostFilm: PlatformMoviePlayback {
    private enum Message {
        case picture(width: UInt32, height: UInt32)
        case event(UInt32, Double)
    }

    private static let films = HostReplies<Message>()
    private var id: UInt32 = 0
    private var sought: ((Bool) -> Void)?

    init?(_ url: URL, _ surface: PlatformVideoSurface, _ queue: DispatchQueue, _ send: @escaping (PlatformMoviePlaybackEvent) -> Void) {
        guard url.isFileURL, !url.path.utf8.contains(0) else { return nil }
        id = Self.films.add { [weak self] message in
            switch message {
            case let .picture(width, height):
                guard let id = self?.id, let frame = Self.picture(id, Int(width), Int(height)) else { return }
                surface.show(frame)
            case let .event(kind, value): queue.async { self?.receive(kind, value, send) }
            }
        }
        guard loom_film_open(id, url.path, { HostFilm.films.send($0, .picture(width: $1, height: $2)) }, { HostFilm.films.send($0, .event($1, $2)) }) else {
            Self.films.remove(id)
            return nil
        }
    }

    var time: Double { loom_film_time(id) }
    func play() { loom_film_play(id) }
    func pause() { loom_film_pause(id) }
    func setVolume(_ volume: Float) { loom_film_volume(id, volume) }

    func seek(to seconds: Double, tolerance: Double, completion: @escaping (Bool) -> Void) {
        sought = completion
        loom_film_seek(id, seconds)
    }

    func close() {
        loom_film_close(id)
        Self.films.remove(id)
    }

    private func receive(_ kind: UInt32, _ value: Double, _ send: (PlatformMoviePlaybackEvent) -> Void) {
        switch kind {
        case 0: send(.ready(duration: value))
        case 1: send(.ended)
        case 2: send(.failed)
        default:
            let completion = sought
            sought = nil
            completion?(true)
        }
    }

    private static func picture(_ id: UInt32, _ width: Int, _ height: Int) -> PlatformVideoFrame? {
        var planes = [UInt8](repeating: 0, count: PlatformVideoFrame.bytes(width: width, height: height))
        return loom_film_copy(id, &planes, planes.count) ? PlatformVideoFrame(width: width, height: height, look: .init(matrix: .bt709), planes: planes) : nil
    }
}
#endif
