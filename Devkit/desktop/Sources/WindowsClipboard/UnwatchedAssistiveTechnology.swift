#if LOOM_PLATFORM_SERVICES
import PlatformServices
import PlatformWindows

final class UnwatchedAssistiveTechnology: WindowsAssistiveSource {
    func currentAssistiveState() -> WindowsAssistiveState { WindowsAssistiveState() }
    func observeChanges(_ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func announce(_ text: String) {}
}
#endif
