#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import PlatformServices

package final class HostCaptureDevices: PlatformCaptureDevices {
    package init() {}
    fileprivate static let readers = HostReplies<Void>()
    private static func answer(_ length: Int) -> String {
        var bytes = [UInt8](repeating: 0, count: length)
        return String(decoding: loom_file_picture_copy(&bytes, length) ? bytes : [], as: UTF8.self)
    }
    var listing = { HostCaptureDevices.answer(loom_capture_devices()) }
    var rates: (String, String) -> (known: String, changed: Bool) = {
        let rates = loom_sound_rates($0, $1)
        return (HostCaptureDevices.answer(rates.length), rates.changed)
    }
    package var microphones: [PlatformCaptureInput] { list("microphone").map { HostCaptureInput($0[1], $0[2], capturesVideo: false) } }
    package var defaultMicrophone: PlatformCaptureInput? { list("microphone").first { $0[3] == "default" }.map { HostCaptureInput($0[1], $0[2], capturesVideo: false) } }
    package var defaultAudioOutputID: String { list("output").first { $0[3] == "default" }?[1] ?? "" }
    package var audioOutputs: [PlatformAudioOutput] { list("output").map { PlatformAudioOutput(id: (UInt32($0[3]) ?? 0) << 8 | (UInt32($0[4]) ?? 0), uniqueID: $0[1], localizedName: $0[2]) } }
    package func cameras(includingMuxed: Bool) -> [PlatformCaptureInput] { list("camera").map { HostCaptureInput($0[1], $0[2], capturesVideo: true) } }

    private func list(_ kind: String) -> [[String]] { listing().split(separator: "\n").map { $0.components(separatedBy: "\t") }.filter { $0.count == 5 && $0[0] == kind } }

    package func observeChanges(on queue: DispatchQueue, _ handler: @escaping () -> Void) -> PlatformObservation {
        var isKnown = false
        let watch = PlatformWatch<String>(queue: queue) { _ in (isKnown ? handler : {})(); isKnown = true }
        let refresh = { [weak watch, listing] in watch?.refresh { $0(listing()) } ?? () }
        refresh()
        watch.follow(PlatformBlockObservation.repeating(every: 3, after: 3, refresh))
        return watch
    }

    package func observeSampleRates(of outputs: [PlatformAudioOutput], _ handler: @escaping () -> Void) -> PlatformObservation {
        let outputs = outputs.map { "\($0.id >> 8)\t\($0.id & 255)" }.joined(separator: "\n")
        var known = rates(outputs, "").known
        guard !known.isEmpty else { return PlatformBlockObservation {} }
        let watch = PlatformWatch<String>(queue: .main) { _ in handler() }
        watch.follow(PlatformBlockObservation.repeating(every: 3, after: 3) { [weak watch, rates] in
            let answer = rates(outputs, known)
            known = answer.known
            if answer.changed { watch?.refresh { $0(known) } }
        })
        return watch
    }

    package func startMicrophone(uniqueID: String?, on queue: DispatchQueue, _ handler: @escaping (PlatformMicrophoneEvent) -> Void) throws -> PlatformMicrophone {
        let recording = HostRecording()
        recording.id = Self.readers.add { [weak recording] in
            guard let id = recording?.id else { return }
            queue.async {
                var samples = [UInt8](repeating: 0, count: 9600), count = 0
                repeat {
                    count = loom_microphone_copy(id, &samples, samples.count)
                    if count != 0 { handler(count < 0 ? .lost : .sound(Array(samples.prefix(count)))) }
                } while count > 0
            }
        }
        let refusal = loom_microphone_open(recording.id, uniqueID ?? "") { HostCaptureDevices.readers.send($0, ()) }
        guard refusal != 0 else { return recording }
        throw refusal == 1 ? PlatformMicrophoneError.denied : .unavailable
    }
}

private final class HostRecording: PlatformMicrophone {
    let sampleRate = 48_000
    var id: UInt32 = 0
    deinit { stop() }
    func stop() {
        loom_microphone_close(id)
        HostCaptureDevices.readers.remove(id)
    }
}

private final class HostCaptureInput: PlatformCaptureInput {
    let uniqueID: String, localizedName: String, capturesVideo: Bool
    let isConnected = true, isSuspended = false, capturesMuxedMedia = false
    init(_ id: String, _ name: String, capturesVideo: Bool) { (uniqueID, localizedName, self.capturesVideo) = (id, name, capturesVideo) }
}
#endif
