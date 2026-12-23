#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
#if os(Windows)
import IsolatedProcess
#endif
import PlatformServices
import PlatformWindows

public final class WindowsPlatform: PlatformServicing {
    #if os(Windows)
    private static var idle: WindowsIdleTime?
    #endif
    private let base: PlatformServicing
    public let pasteboard: PlatformPasteboard
    public let screens: PlatformScreens
    public let workspace: PlatformWorkspace
    public let filePanels: PlatformFilePanels
    public let mediaControls: PlatformMediaControls
    public let input: PlatformInput
    public let network: PlatformNetwork
    public let application: PlatformApplication
    public let sounds: PlatformSounds
    public let accessibility: PlatformAccessibility
    public var cursor: PlatformCursor { base.cursor }
    public var haptics: PlatformHaptics { base.haptics }
    public var notifications: PlatformNotifications { base.notifications }
    public var sharing: PlatformSharing { base.sharing }
    public var glass: PlatformGlassFactory { base.glass }
    public var mapSnapshots: PlatformMapSnapshots { base.mapSnapshots }
    public let capturePermissions: PlatformCapturePermissions
    public let location: PlatformLocation
    public var userVerification: PlatformUserVerification { base.userVerification }
    public var fonts: PlatformFonts { base.fonts }
    public var formulaFonts: PlatformFormulaFonts { base.formulaFonts }
    public var compositor: PlatformCompositor { base.compositor }
    public var geocoder: PlatformGeocoder { base.geocoder }
    public var biometricsAvailable: Bool { base.biometricsAvailable }
    public var passkeys: PlatformPasskeys { base.passkeys }

    init(_ owner: ClipboardOwner, idle: (() -> TimeInterval)? = nil, tray: TrayOwner? = nil, appearance: WindowsAppearanceCenter? = nil) {
        base = Platform.current
        input = idle.map { [base] in HostInput(base: base.input, idle: $0) } ?? base.input
        let items = tray.map { StatusItems(owner: $0, title: ProcessInfo.processInfo.processName) }
        application = items == nil && appearance == nil ? base.application
            : WindowsHostApplication(base: base.application, makeStatusItem: items?.make, appearance: appearance)
        accessibility = appearance.map { WindowsAccessibility(appearance: $0, assistive: UnwatchedAssistiveTechnology()) } ?? base.accessibility
        pasteboard = WindowsPasteboard(Clipboard(owner))
        #if os(Windows)
        workspace = WindowsWorkspace(shell: HostShell(), events: WindowsSessionEvents(bus: HostSessionEvents(), deliver: Self.onMain),
                                     base: base.workspace, deliver: Self.onMain)
        screens = WindowsScreens()
        filePanels = WindowsFilePanels(driver: HostFileDialogs(), deliver: Self.onMain)
        mediaControls = WindowsMediaControls(host: HostMediaControls())
        network = WindowsNetwork(source: HostNetwork())
        capturePermissions = WindowsCapturePermissions(host: HostCapture(), deliver: Self.onMain)
        location = WindowsLocation(host: HostLocation(), onMain: Self.onMain)
        sounds = WindowsFeedback(cursorHost: HostSounds(), soundHost: HostSounds())
        #else
        workspace = base.workspace
        screens = base.screens
        filePanels = base.filePanels
        mediaControls = base.mediaControls
        network = base.network
        capturePermissions = base.capturePermissions
        location = base.location
        sounds = base.sounds
        #endif
    }

    #if os(Windows)
    private static var drained = false

    public static func drain() {
        drained = false
        DispatchQueue.main.async { drained = true }
        for _ in 0..<16 where !drained { _ = RunLoop.main.run(mode: .default, before: .distantPast) }
        if !drained { loom_host_signal() }
    }

    static func onMain(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
        loom_host_signal()
    }
    #endif

    public func pasteboard(named name: String) -> PlatformPasteboard { base.pasteboard(named: name) }
    public func distanceString(meters: Double) -> String { base.distanceString(meters: meters) }
    public func isolatedService(_ helper: IsolatedHelper) -> IsolatedService { base.isolatedService(helper) }

    public static func copy(_ text: String) -> Bool {
        let board = Platform.current.pasteboard
        if let native = board as? WindowsPasteboard { return native.copyText(text) }
        return board.copy(text)
    }

    #if os(Windows)
    static func systemIdleTime() -> WindowsIdleTime {
        WindowsIdleTime(lastInput: { UInt32(exactly: loom_idle_last_input()) }, ticks: { loom_idle_ticks() })
    }

    public static func install() {
        ProcessIsolatedBackend.install()
        let idle = systemIdleTime()
        WindowsPlatform.idle = idle
        loom_input_observe { WindowsPlatform.idle?.inputReceived() }
        let platform = WindowsPlatform(NativeOwner(), idle: { idle.current }, tray: NativeTray.shared,
                                       appearance: WindowsAppearanceCenter(source: HostAppearance(), deliver: onMain))
        Platform.install(platform)
        (platform.screens as? WindowsScreens)?.follow()
    }
    #endif
}
#endif
