import Foundation
import LoomCore
import LoomUI

extension LoomView: LoomAudioHost {
    public var audioPlugin: LoomAudioPlugin? { plugin(LoomAudioPlugin.self) }
}

extension LoomAudio {
    private static let memoryPressure: DispatchSourceMemoryPressure = {
        let source = DispatchSource.makeMemoryPressureSource(eventMask: [.warning, .critical], queue: .main)
        source.setEventHandler { LoomAudioLibrary.clearCache() }
        source.resume()
        return source
    }()

    static func watchMemoryPressure() { _ = memoryPressure }

    static func registerViews() {
        LoomPlugins.register { view, document in
            LoomAudioPlugin.applies(to: document) ? LoomAudioPlugin(view: view) : nil
        }
    }
}

extension LoomAudioPlugin: LoomViewPlugin {
    public static func attach(to view: LoomView, engine: LoomAudioEngine) -> LoomAudioPlugin {
        LoomAudioPlugin(view: view, engine: engine)
    }

    public var renderOrder: Int { 1000 }

    public func didRender(_ view: LoomView) { didRender() }
    public func detach(_ view: LoomView) { detach() }
}
