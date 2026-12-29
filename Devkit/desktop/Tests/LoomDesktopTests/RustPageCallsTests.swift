#if DEBUG && (os(Linux) || os(Windows))
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

class RustPageTestCase: DesktopTextTestCase {
    let window = TestRenderWindow()
    private var reference = HostedFrames()
    func recorded<T: Decodable>(_ file: String) throws -> T {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("CheckScreens/\(file).json")
        return try reference.next(name, in: JSONDecoder().decode([String: [T]].self, from: Data(contentsOf: url)))
    }
    func play(_ source: String, inRust: Bool, _ steps: [(Screen) -> Void], step: Double = 1.0 / 60, prepare: (Screen) -> Void = { _ in }, staysInRust: Bool = true, look: @escaping (Screen) -> Void) throws -> Data {
        let previous = (RustHostedPage.isOn, GlassHost.capturing)
        var clock = 0.0
        (RustHostedPage.isOn, GlassHost.capturing) = (inRust, true)
        defer { (RustHostedPage.isOn, GlassHost.capturing) = previous }
        let screen = try make(source, held: true)
        prepare(screen)
        return try captureData(size, frame: { [unowned self] scale in
            (clock, window.wake) = (clock + step, nil)
            window.perform { screen.frame(size, scale: scale, time: clock) }
            if staysInRust { XCTAssertEqual(screen.drawsRustPage, inRust) }
        }) { index in
            look(screen)
            guard index < steps.count else { return false }
            steps[index](screen)
            return true
        }
    }
}
#endif
