#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

private enum Capability {
    private static let replies = HostReplies<Int32?>()

    static func access(_ name: String) -> Int32? { known(loom_capability_access(name)) }

    static func request(_ name: String, _ reply: @escaping (Int32?) -> Void) {
        loom_capability_request(replies.add(reply), name) { Capability.replies.answer($0, Capability.known($1)) }
    }

    private static func known(_ status: Int32) -> Int32? { status < 0 ? nil : status }
}

final class HostCapture: WindowsCaptureHost {
    func access(to device: PlatformCaptureDevice) -> Int32? { Capability.access(Self.name(device)) }

    func requestAccess(to device: PlatformCaptureDevice, reply: @escaping (Int32?) -> Void) { Capability.request(Self.name(device), reply) }

    private static func name(_ device: PlatformCaptureDevice) -> String {
        switch device {
        case .audio: return "microphone"
        case .video: return "webcam"
        }
    }
}

final class HostLocation: PlatformLocation {
    private static let places = HostReplies<LoomPlace>()

    func requestFix(accuracy: PlatformLocationAccuracy, completion: @escaping (Result<PlatformLocationFix, PlatformLocationError>) -> Void) -> PlatformObservation {
        let pending = PendingLocationRequest(onMain: WindowsPlatform.onMain, completion: completion)
        let id = Self.places.add { [weak pending] in pending?.finish(Self.result($0)) }
        WindowsPlatform.onMain { [weak pending] in
            guard pending?.isActive == true else { return }
            loom_location_find(id, accuracy == .street ? 100 : 3_000) { HostLocation.places.answer($0, $1) }
        }
        return PlatformBlockObservation {
            pending.cancel()
            Self.places.remove(id)
            loom_location_cancel(id)
        }
    }

    static func result(_ place: LoomPlace) -> Result<PlatformLocationFix, PlatformLocationError> {
        switch place.failure {
        case 0: return PlatformLocationFix(latitude: place.latitude, longitude: place.longitude, accuracy: place.accuracy, altitude: place.altitude,
                                           altitudeAccuracy: place.altitude_accuracy, course: place.heading, speed: place.speed,
                                           date: Date(timeIntervalSince1970: place.time)).map(Result.success) ?? .failure(.unavailable)
        case 1: return .failure(.denied)
        case 3: return .failure(.restricted)
        default: return .failure(.unavailable)
        }
    }
}
#endif
