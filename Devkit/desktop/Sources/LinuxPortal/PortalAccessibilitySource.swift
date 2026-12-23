import PlatformLinux
import PlatformServices

final class PortalAccessibilitySource: LinuxAccessibilitySource {
    private let appearance: PortalAppearance

    init(appearance: PortalAppearance) { self.appearance = appearance }

    func currentState() -> LinuxAccessibilityState { LinuxAccessibilityState(reduceMotion: appearance.reduceMotion) }
    func observeChanges(_ handler: @escaping () -> Void) -> PlatformObservation { appearance.observeDisplayOptions(handler) }
    func announce(_ text: String) {}
}
