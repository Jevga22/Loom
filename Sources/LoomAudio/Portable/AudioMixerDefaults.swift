#if LOOM_PORTABLE
extension LoomAudioEngine {
    public convenience init(offline: Bool) {
        self.init(offline: offline, driver: LoomAudioMixer(offline: offline))
    }
}

extension LoomAudio {
    static func registerViews() {}
    static func watchMemoryPressure() {}
}
#endif
