#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import WinSDK
import XCTest
@testable import WindowsClipboard

final class ScreenShareTests: XCTestCase {
    private let settings = PlatformSharePreviewSettings(maximumWidth: 100, maximumHeight: 100, framesPerSecond: 20, showsCursor: false)

    private func show(_ content: AnyObject, _ surface: PlatformVideoSurface) {
        let former = WindowsPlatform.makeSharePreview
        addTeardownBlock { WindowsPlatform.makeSharePreview = former }
        WindowsPlatform.makeSharePreview = { (content, surface) }
    }

    func testAShareIsPreviewedInWhatTheProgramMakes() {
        let content = NSObject()
        show(content, CameraRecording.makeLayer())
        let sharing = WindowsPlatform(FakeOwner()).screenSharing
        XCTAssertTrue(sharing?.preview(of: "desktop_capturer_window_1", settings)?.content === content)
        for id in ["desktop_capturer_window_0", "desktop_capturer_screen_-1"] { XCTAssertNil(sharing?.preview(of: id, settings)) }
    }

    func testEverySourceHasItsKindNumberAndSize() {
        let current = HostScreenShare().currentSources()
        for (sources, kind) in [(current.screens, .screen), (current.windows, .window)] as [([PlatformShareSource], PlatformShareSource.Kind)] {
            XCTAssertTrue(sources.allSatisfy { $0.kind == kind && PlatformShareSource.target(of: $0.id)?.kind == kind })
            XCTAssertTrue(sources.allSatisfy { !$0.title.isEmpty && (1...100_000).contains($0.pixelWidth) && (1...100_000).contains($0.pixelHeight) })
        }
    }

    func testAPreviewShowsAVisibleWindowUntilItCloses() throws {
        let window = try XCTUnwrap(OwnWindow()), surface = Surface()
        addTeardownBlock { window.close() }
        try XCTSkipUnless(IsWindowVisible(window.handle), "needs a visible desktop")
        show(surface, surface)
        let shown = expectation(description: "The window is shown")
        shown.assertForOverFulfill = false
        let closed = expectation(description: "The preview has ended")
        surface.shown = { frame in
            XCTAssertEqual([frame.width, frame.height], [100, 50])
            if frame.planes.prefix(100 * 50).allSatisfy({ $0 == 235 }) { shown.fulfill() }
        }
        surface.cleared = { closed.fulfill() }
        let preview = try XCTUnwrap(HostScreenShare().preview(of: "desktop_capturer_window_\(Int(bitPattern: window.handle))", settings))
        preview.setRunning(true)
        wait(for: [shown], timeout: 10)
        window.close()
        wait(for: [closed], timeout: 10)
    }
}

private final class Surface: PlatformVideoSurface {
    let isShown = true
    var shown: (PlatformVideoFrame) -> Void = { _ in }
    var cleared: () -> Void = {}

    func show(_ frame: PlatformVideoFrame) { shown(frame) }
    func clear() { cleared() }
}

private final class OwnWindow {
    private(set) var handle: HWND?
    private let closed = DispatchSemaphore(value: 0)
    private var isOpen = true

    init?() {
        let opened = DispatchSemaphore(value: 0)
        Thread.detachNewThread { [self] in
            let style = DWORD(WS_POPUP) | DWORD(WS_VISIBLE) | DWORD(SS_WHITERECT)
            handle = CreateWindowExW(DWORD(WS_EX_NOACTIVATE), Array("STATIC".utf16) + [0], Array("Loom preview".utf16) + [0], style,
                                     -4000, -4000, 200, 100, nil, nil, nil, nil)
            opened.signal()
            var message = MSG()
            while IsWindow(handle), GetMessageW(&message, nil, 0, 0) {
                if message.message == UINT(WM_APP) { DestroyWindow(handle) }
                DispatchMessageW(&message)
            }
            closed.signal()
        }
        opened.wait()
        if handle == nil { return nil }
    }

    func close() {
        guard isOpen else { return }
        isOpen = false
        if PostMessageW(handle, UINT(WM_APP), 0, 0) { closed.wait() }
    }
}
#endif
