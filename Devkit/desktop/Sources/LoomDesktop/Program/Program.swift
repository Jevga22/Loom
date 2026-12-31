import CLoomHost
import Foundation
import LoomCore
import LoomRenderer
#if LOOM_PLATFORM_SERVICES
import PlatformServices
#endif

public enum LoomDesktopProgram {
    public static func run() -> Never {
        #if os(Linux) || os(Windows) || os(Android)
        ZoneData.install()
        #endif
        #if os(Windows)
        SystemTimeZone.use()
        #endif
        do {
            let options = try Options(Array(CommandLine.arguments.dropFirst()), startsSounds: true)
            Log.verbose = options.verbose
            if let text = options.spell { exit(loom_host_spell(text, options.verbose)) }
            #if os(macOS)
            ReducedMotion.install()
            ReducedMotion.followVoiceOver()
            if options.followsSystem { ReducedMotion.followTransparency() }
            #endif
            GlassSetting.requested = options.glass
            Desktop.installPlatform(followsSystem: options.followsSystem)
            #if LOOM_PLATFORM_SERVICES
            if options.verbose {
                func describe() -> String {
                    Platform.current.screens.all.map { "\($0.displayID ?? 0) \(Int($0.frame.minX)),\(Int($0.frame.minY)) \(Int($0.frame.width))x\(Int($0.frame.height))" }.joined(separator: " | ")
                }
                Log.warn("displays: " + describe())
                Desktop.displays = Platform.current.screens.observeParameters { Log.warn("displays changed: " + describe()) }
                let input = Platform.current.input
                func listLanguages(_: Notification? = nil) {
                    Log.warn("keyboard: \(input.keyboardLanguage ?? "unknown") of \(input.keyboardLanguages.joined(separator: ", "))")
                }
                listLanguages()
                _ = NotificationCenter.default.addObserver(forName: input.keyboardSelectionDidChange, object: nil, queue: nil, using: listLanguages)
                #if os(Windows)
                Desktop.network = Platform.current.network.observePath(on: .main) { Log.warn("network: connected \($0.isConnected), metered \($0.isMetered)") }
                #endif
                let application = Platform.current.application, accessibility = Platform.current.accessibility
                func report() {
                    let accent = application.accentColor.map { color in
                        "#" + [color.red, color.green, color.blue].map { String(format: "%02x", Int(($0 * 255).rounded())) }.joined()
                    }
                    Log.warn("appearance: dark \(application.effectiveAppearance == .dark), accent \(accent ?? "none"), "
                        + "reduced motion \(accessibility.reduceMotion), reduced transparency \(accessibility.reduceTransparency), "
                        + "screen reader \(accessibility.voiceOverEnabled)")
                }
                report()
                Desktop.settings = [application.observeAppearance(report), accessibility.observeDisplayOptions(report),
                                    accessibility.observeAssistiveTechnology(report)]
                Desktop.settings.append(Platform.current.power.observeBattery(on: .main) { battery in
                    Log.warn("battery: " + (battery.percent.map { "\($0)%" } ?? "absent"))
                })
            }
            #endif
            if options.shot == nil {
                HostAudio.install(advice: ", --sounds can name its file")
                Desktop.followMainQueue()
            }
            if !options.isFixture, options.shot == nil || ProcessInfo.processInfo.environment["DICPATH"] != nil {
                Desktop.installSpeller(inBackground: options.shot == nil)
            }
            if options.shot != nil { Desktop.beginShot() }
            let finished = try Desktop.run(Desktop.start(with: Screen(options)), options)
            exit(finished ? 0 : 1)
        } catch is Options.HelpRequested {
            print(Options.usage)
            exit(0)
        } catch {
            Log.warn("\(error)")
            exit(1)
        }
    }
}
