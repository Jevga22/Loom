#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices
import PlatformWindows
import WinSDK
import XCTest
@testable import WindowsClipboard

final class WebViewTests: XCTestCase {
    private static let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-web-\(Foundation.UUID().uuidString)")
    private static let pages = [
        "one": "<title>One</title><a id=link href=two>a</a><script>webkit.messageHandlers.app.postMessage({event: 'ready', raw: typeof chrome.webview, count: 1})</script>",
        "two": "<title>Two</title>two words",
        "frame": "<title>Frame</title><iframe src=one></iframe>",
        "box": "<title>Box</title><script>webkit.messageHandlers.app.postMessage({event: 'boxed'})</script>",
        "fields": "<title>Fields</title><input id=first><input id=last>",
        "keys": "<title>Keys</title><body style='height: 3000px'><input id=first><script>let kept = 0, keys = []; for (const kind of ['keydown', 'wheel']) addEventListener(kind, e => { keys.push((e.ctrlKey ? 'Ctrl+' : '') + (e.keyCode || kind)); if (e.keyCode == kept) e.preventDefault() }); addEventListener('paste', e => e.preventDefault())</script>",
        "framed": "<title>Framed</title><iframe src=keys></iframe>",
        "ask": "<title>Ask</title><script>webkit.messageHandlers.app.postMessage({event: String(confirm('Sure?')) + typeof prompt('Name')})</script>",
    ]

    override class func tearDown() {
        super.tearDown()
        let end = Date(timeIntervalSinceNow: 10)
        while FileManager.default.fileExists(atPath: folder.path), Date() < end {
            try? FileManager.default.removeItem(at: folder)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
        }
    }

    private final class Pane: HostWebPane {
        weak var page: HostWebPage?
        var log: [String] = []
        var takesKey: (String) -> Bool = { _ in false }
        var frame = CGRect.zero
        var isHidden = false
        var alphaValue: CGFloat = 1
        var bounds = CGRect.zero
        var exposedBounds: CGRect { .zero }
        var isConcealed: Bool { false }
        var isFlipped: Bool { true }
        var hostWindow: PlatformWindow? { nil }
        var parentHost: PlatformHost? { nil }
        var subhosts: [PlatformHost] { [] }
        func pageTookFocus() { log.append("focus") }
        func pageGaveFocus(back: Bool) { log.append(back ? "back" : "next"); page?.unfocus() }
        func pageWasPressed(_ button: UInt32, at point: CGPoint) { log.append("press \(button) \(Int(point.x)),\(Int(point.y))") }
        func pageOffersKey(_ name: String, modifiers: UInt32) -> Bool { log.append("\(name) \(modifiers)"); return takesKey(name) }
        func isWithin(_ ancestor: PlatformHost) -> Bool { false }
        func point(_ point: CGPoint, toHost target: PlatformHost?) -> CGPoint { point }
        func point(_ point: CGPoint, fromHost source: PlatformHost?) -> CGPoint { point }
        func rect(_ rect: CGRect, toHost target: PlatformHost?) -> CGRect { rect }
        func rect(_ rect: CGRect, fromHost source: PlatformHost?) -> CGRect { rect }
        func attachSlot(_ slot: PlatformHost, below sibling: PlatformHost?) {}
        func removeFromSuperview() {}
        func deliver(_ event: PlatformInputEvent) {}
        func observeLayout(_ changed: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    }

    private final class Browser {
        var view: PlatformWebView!
        var log: [String] = [], messages: [PlatformWebMessage] = [], windows: [PlatformWindow?] = []
        var allows: (URL?) -> Bool = { _ in true }

        init(store: PlatformWebStore = .ephemeral, folder: URL = WebViewTests.folder, _ change: (PlatformWebViewSetup) -> Void = { _ in }) {
            let setup = PlatformWebViewSetup(messageName: "app", store: store)
            setup.loaders = ["site": { url, reply in
                let name = url.lastPathComponent, page = WebViewTests.pages[name]
                var headers = ["Content-Type": "text/html"]
                if name == "box" { headers["Content-Security-Policy"] = "sandbox allow-scripts" }
                reply(.success(PlatformWebResponse(status: page == nil ? 404 : 200, headers: headers, body: Data((page ?? "none").utf8))))
                return nil
            }]
            change(setup)
            view = WindowsWebViews(host: HostWebViews(folder: folder)).makeView(setup) { [unowned self] in receive($0) }
        }

        private func receive(_ event: PlatformWebEvent) {
            switch event {
            case let .decide(request, reply): log.append("decide \(request.url?.lastPathComponent ?? "")\(request.isLink ? " link" : "")"); reply(allows(request.url))
            case .started: log.append("started")
            case .committed: log.append("committed")
            case .finished: log.append("finished")
            case let .failed(error, isCommitted): log.append("failed \(error) \(isCommitted)")
            case let .address(url): log.append("address \(url.lastPathComponent)\(url.fragment.map { "#" + $0 } ?? "")")
            case let .title(title): if !title.isEmpty { log.append("title \(title)") }
            case let .message(message): messages.append(message)
            case let .newWindow(url): log.append("window \(url.lastPathComponent)")
            case let .confirm(text, reply): log.append("confirm \(text)"); reply(true)
            case let .window(window): windows.append(window)
            default: break
            }
        }

        func load(_ page: String) { _ = view.load(PlatformWebRequest(URL(string: "site://pages/\(page)")!)) }

        func wait(_ what: String = "finished", seconds: TimeInterval = 20, file: StaticString = #filePath, line: UInt = #line) {
            let end = Date(timeIntervalSinceNow: seconds)
            while !log.contains(what), Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
            XCTAssertTrue(log.contains(what), "\(what) in \(log)", file: file, line: line)
        }

        func click(_ id: String) {
            loom_web_call(HostWebViews.lastPage?.id ?? 0, 0, "Runtime.evaluate", #"{"userGesture": true, "expression": "document.getElementById('\#(id)').click()"}"#)
        }

        func ask(_ function: String, isolated: Bool = false) -> Any? {
            var answer: Result<Any?, PlatformWebScriptError>?
            view.call(function, arguments: [:], isolated: isolated) { answer = $0 }
            let end = Date(timeIntervalSinceNow: 20)
            while answer == nil, Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
            return (try? answer?.get()) ?? nil
        }

        func take() -> [String] { defer { log = [] }; return log }
    }

    override func setUpWithError() throws { try XCTSkipUnless(HostWebViews.isAvailable, "WebView2 isn't installed") }

    func testAPageLoadsInTheOrderOfTheContractAndSendsAMessage() {
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("one")
        browser.wait()
        XCTAssertEqual(browser.take().filter { !$0.hasPrefix("title") }, ["address one", "decide one", "started", "committed", "finished"])
        XCTAssertEqual(browser.messages, [PlatformWebMessage(body: ["event": "ready", "raw": "undefined"], isMainFrame: true, origin: PlatformWebOrigin(scheme: "site", host: "pages", port: nil))])
        XCTAssertEqual(browser.ask("return 2 + 3") as? Int, 5)
        XCTAssertEqual(browser.ask("return typeof webkit", isolated: true) as? String, "undefined")
    }

    func testALinkAFragmentAndTheHistory() {
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("one")
        browser.wait()
        _ = browser.take()
        browser.click("link")
        browser.wait()
        XCTAssertEqual(browser.take().filter { !$0.hasPrefix("title") }, ["decide two link", "address two", "started", "committed", "finished"])
        browser.view.run("location.hash = 'part'", completion: nil)
        browser.wait("address two#part")
        XCTAssertEqual(browser.take(), ["address two#part"])
        _ = browser.ask("return 1")
        XCTAssertEqual(browser.view.history.back.count, 2)
        browser.view.go(to: browser.view.history.back[0])
        browser.wait()
        XCTAssertEqual(browser.view.url?.lastPathComponent, "one")
    }

    func testARefusedLinkStaysOnThePage() {
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("one")
        browser.wait()
        _ = browser.take()
        browser.allows = { _ in false }
        browser.click("link")
        browser.wait("decide two link")
        XCTAssertEqual(browser.ask("return document.title") as? String, "One")
        XCTAssertEqual(browser.take(), ["decide two link"])
        XCTAssertEqual(browser.view.url?.lastPathComponent, "one")
    }

    func testAFrameAndASandboxedPageHaveNoOrigin() {
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("frame")
        browser.wait()
        XCTAssertEqual(browser.messages, [PlatformWebMessage(body: ["event": "ready", "raw": "undefined"], isMainFrame: false, origin: nil)])
        _ = browser.take()
        browser.messages = []
        browser.load("box")
        browser.wait()
        XCTAssertEqual(browser.messages, [PlatformWebMessage(body: ["event": "boxed"], isMainFrame: true, origin: nil)])
    }

    func testDialogsAreAnswered() {
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("ask")
        browser.wait()
        XCTAssertTrue(browser.log.contains("confirm Sure?"))
        XCTAssertEqual(browser.messages.first?.fields, ["event": "trueobject"])
    }

    func testStoresAreSeparateAndAPrivateOneKeepsNothing() {
        let id = Foundation.UUID()
        func value(_ store: PlatformWebStore, writes: Bool) -> String? {
            let browser = Browser(store: store)
            defer { browser.view.close() }
            browser.load("two")
            browser.wait()
            if writes { _ = browser.ask("localStorage.setItem('key', 'kept')") }
            return browser.ask("return String(localStorage.getItem('key'))") as? String
        }
        XCTAssertEqual(value(.profile(id), writes: true), "kept")
        XCTAssertEqual(value(.profile(id), writes: false), "kept")
        XCTAssertEqual(value(.profile(Foundation.UUID()), writes: false), "null")
        XCTAssertEqual(value(.ephemeral, writes: true), "kept")
        XCTAssertEqual(value(.ephemeral, writes: false), "null")
    }

    func testThePageFollowsItsPlaceInTheWindow() throws {
        let name = Array("STATIC".utf16) + [0]
        let window = try XCTUnwrap(CreateWindowExW(0, name, nil, DWORD(WS_OVERLAPPEDWINDOW), 0, 0, 400, 300, nil, nil, nil, nil))
        defer { DestroyWindow(window) }
        let browser = Browser()
        browser.load("two")
        browser.wait()
        XCTAssertNil(GetWindow(window, UINT(GW_CHILD)))
        let page = try XCTUnwrap(HostWebViews.lastPage)
        page.settle(in: UInt64(UInt(bitPattern: window)), area: CGRect(x: 10, y: -20, width: 200, height: 100), clip: CGRect(x: 10, y: 0, width: 200, height: 80))
        let pane = try XCTUnwrap(GetWindow(window, UINT(GW_CHILD)))
        var rect = RECT()
        GetClientRect(pane, &rect)
        XCTAssertEqual([rect.right, rect.bottom], [200, 80])
        XCTAssertEqual(try XCTUnwrap(browser.ask("return innerWidth * devicePixelRatio") as? Double), 200, accuracy: 2)
        browser.view.close()
        XCTAssertNil(GetWindow(window, UINT(GW_CHILD)))
    }

    func testKeysGoToThePageUntilTabOrTheAppTakesThem() throws {
        let pane = Pane()
        HostWebViews.makePane = { pane }
        defer { HostWebViews.makePane = { nil } }
        let window = try XCTUnwrap(CreateWindowExW(DWORD(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW), Array("STATIC".utf16) + [0], nil, DWORD(WS_POPUP) | DWORD(WS_VISIBLE), -4000, -4000, 400, 300, nil, nil, nil, nil))
        defer { DestroyWindow(window) }
        let browser = Browser()
        defer { browser.view.close() }
        browser.load("fields")
        browser.wait()
        let page = try XCTUnwrap(HostWebViews.lastPage)
        page.settle(in: UInt64(UInt(bitPattern: window)), area: CGRect(x: 0, y: 0, width: 400, height: 300), clip: CGRect(x: 0, y: 0, width: 400, height: 300))
        func active() -> String { browser.ask("return document.activeElement.id + '=' + document.activeElement.value") as? String ?? "" }
        func until(_ done: () -> Bool, line: UInt = #line) {
            let end = Date(timeIntervalSinceNow: 10)
            while !done(), Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
            XCTAssertTrue(done(), "\(pane.log) \(active())", line: line)
        }
        func type(_ text: String) { for unit in text.utf16 { PostMessageW(GetFocus(), UINT(WM_CHAR), WPARAM(unit), 1) } }
        func tab() {
            PostMessageW(GetFocus(), UINT(WM_KEYDOWN), WPARAM(VK_TAB), 1)
            PostMessageW(GetFocus(), UINT(WM_KEYUP), WPARAM(VK_TAB), LPARAM(bitPattern: 0xC000_0001))
        }

        page.focus(step: 1)
        until { page.hasFocus }
        until { active() == "first=" }
        type("ab")
        until { active() == "first=ab" }
        tab()
        until { active() == "last=" }
        XCTAssertEqual(pane.log, ["focus"])
        tab()
        until { pane.log == ["focus", "next"] && !page.hasFocus }
        XCTAssertEqual(GetFocus(), window)
        page.focus(step: -1)
        until { page.hasFocus && active() == "last=" }
        page.unfocus()
        until { !page.hasFocus }
        XCTAssertEqual(GetFocus(), window)
        page.focus()
        until { page.hasFocus }
        browser.view.close()
        XCTAssertEqual(GetFocus(), window)
    }

    private struct Typing {
        let pane: Pane
        let browser: Browser

        func heard() -> String { browser.ask("return keys.splice(0).join(' ')") as? String ?? "" }

        func press(_ keys: Int32..., holding held: [Int32] = [], again: Bool = false) {
            var states = [UInt8](repeating: 0, count: 256)
            for key in held { states[Int(key)] = 0x80 }
            SetKeyboardState(&states)
            for key in keys {
                PostMessageW(GetFocus(), UINT(WM_KEYDOWN), WPARAM(key), again ? 0x4000_0001 : 1)
                PostMessageW(GetFocus(), UINT(WM_KEYUP), WPARAM(key), LPARAM(bitPattern: 0xC000_0001))
            }
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
            for key in held { states[Int(key)] = 0 }
            SetKeyboardState(&states)
        }

        func turnWheel() {
            let place: LPARAM = -3900 & 0xFFFF
            PostMessageW(GetFocus(), UINT(WM_MOUSEWHEEL), 120 << 16 | WPARAM(MK_CONTROL), place << 16 | place)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.4))
        }
    }

    private func typing(in name: String = "keys", _ body: (Typing) throws -> Void) throws {
        let pane = Pane()
        HostWebViews.makePane = { pane }
        defer { HostWebViews.makePane = { nil } }
        let window = try XCTUnwrap(CreateWindowExW(DWORD(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW), Array("STATIC".utf16) + [0], nil, DWORD(WS_POPUP) | DWORD(WS_VISIBLE), -4000, -4000, 400, 300, nil, nil, nil, nil))
        defer { DestroyWindow(window) }
        let browser = Browser()
        defer { browser.view.close() }
        browser.load(name)
        browser.wait()
        let page = try XCTUnwrap(HostWebViews.lastPage)
        page.settle(in: UInt64(UInt(bitPattern: window)), area: CGRect(x: 0, y: 0, width: 400, height: 300), clip: CGRect(x: 0, y: 0, width: 400, height: 300))
        page.focus(step: 1)
        let end = Date(timeIntervalSinceNow: 10)
        while !page.hasFocus, Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
        XCTAssertEqual(browser.ask("return (document.activeElement.contentDocument || document).activeElement.id") as? String, "first")
        pane.log = []
        try body(Typing(pane: pane, browser: browser))
    }

    func testEscapeAsksTheAppBeforeThePage() throws {
        try typing { typing in
            typing.press(VK_ESCAPE)
            XCTAssertEqual(typing.pane.log, ["escape 0"])
            XCTAssertEqual(typing.heard(), "27")
            typing.pane.takesKey = { $0 == "escape" }
            typing.press(VK_ESCAPE)
            typing.press(VK_ESCAPE, again: true)
            XCTAssertEqual(typing.pane.log, ["escape 0", "escape 0", "escape 32"])
            XCTAssertEqual(typing.heard(), "")
            typing.pane.takesKey = { _ in typing.browser.view.close(); return true }
            typing.press(VK_ESCAPE)
            XCTAssertEqual(typing.pane.log.count, 4)
            XCTAssertNil(HostWebViews.lastPage)
        }
    }

    func testEscapeLeavesTheFullScreenOfThePageFirst() throws {
        try typing { typing in
            loom_web_call(HostWebViews.lastPage?.id ?? 0, 0, "Runtime.evaluate", #"{"userGesture": true, "expression": "document.body.requestFullscreen()"}"#)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 1))
            XCTAssertEqual(typing.browser.ask("return document.fullscreenElement != null") as? Bool, true)
            typing.pane.takesKey = { _ in true }
            typing.press(VK_ESCAPE)
            XCTAssertEqual(typing.pane.log, [])
            XCTAssertEqual(typing.browser.ask("return document.fullscreenElement == null") as? Bool, true)
            typing.press(VK_ESCAPE)
            XCTAssertEqual(typing.pane.log, ["escape 0"])
        }
    }

    func testAShortcutGoesToTheAppUnlessThePageKeepsIt() throws {
        try typing { typing in
            typing.press(0x46, holding: [VK_CONTROL])
            typing.press(0x47, holding: [VK_CONTROL, VK_SHIFT], again: true)
            XCTAssertEqual(typing.pane.log, ["f 18", "g 51"])
            XCTAssertEqual(typing.heard(), "Ctrl+70 Ctrl+71")
            _ = typing.browser.ask("kept = 70")
            typing.press(0x46, holding: [VK_CONTROL])
            XCTAssertEqual(typing.pane.log.count, 2)
            XCTAssertEqual(typing.heard(), "Ctrl+70")
        }
    }

    func testTheKeysOfAPageInAFrameReachTheAppToo() throws {
        try typing(in: "framed") { typing in
            typing.press(VK_ESCAPE)
            typing.press(0x46, holding: [VK_CONTROL])
            XCTAssertEqual(typing.pane.log, ["escape 0", "f 18"])
        }
    }

    func testThePageKeepsTypingEditingAndMovingKeys() throws {
        try typing { typing in
            typing.pane.takesKey = { _ in true }
            typing.press(0x41, 0x42, 0x43, 0x49, 0x55, 0x56, 0x58, 0x59, 0x5A, holding: [VK_CONTROL])
            typing.press(0x51, holding: [VK_CONTROL, VK_MENU])
            typing.press(0x46, VK_LEFT, VK_RETURN, VK_DELETE)
            XCTAssertEqual(typing.pane.log, [])
            XCTAssertEqual(typing.heard(), "Ctrl+65 Ctrl+66 Ctrl+67 Ctrl+73 Ctrl+85 Ctrl+86 Ctrl+88 Ctrl+89 Ctrl+90 Ctrl+81 70 37 13 46")
        }
    }

    func testCtrlAndTheWheelLeaveTheSizeOfThePage() throws {
        try typing { typing in
            let size = typing.browser.ask("return devicePixelRatio") as? Double
            for _ in 0 ..< 3 { typing.turnWheel() }
            XCTAssertTrue(typing.heard().contains("Ctrl+wheel"))
            XCTAssertEqual(typing.browser.ask("return devicePixelRatio") as? Double, size)
        }
    }

    func testAPressAnywhereInThePageReachesItsPane() throws {
        let pane = Pane()
        pane.bounds = CGRect(x: 0, y: 0, width: 100, height: 50)
        HostWebViews.makePane = { pane }
        defer { HostWebViews.makePane = { nil } }
        let window = try XCTUnwrap(CreateWindowExW(0, Array("STATIC".utf16) + [0], nil, DWORD(WS_OVERLAPPEDWINDOW), 0, 0, 400, 300, nil, nil, nil, nil))
        defer { DestroyWindow(window) }
        let browser = Browser()
        browser.load("two")
        browser.wait()
        let page = try XCTUnwrap(HostWebViews.lastPage)
        page.settle(in: UInt64(UInt(bitPattern: window)), area: CGRect(x: 10, y: -20, width: 200, height: 100), clip: CGRect(x: 10, y: 0, width: 200, height: 80))
        let child = try XCTUnwrap(GetWindow(window, UINT(GW_CHILD)))
        for (message, place) in [(WM_LBUTTONDOWN, 0x0014_001E), (WM_RBUTTONDOWN, 0x0000_0002), (WM_MBUTTONDOWN, 0), (WM_CREATE, 0)] {
            SendMessageW(child, UINT(WM_PARENTNOTIFY), WPARAM(message), LPARAM(place))
        }
        XCTAssertEqual(pane.log, [])
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
        XCTAssertEqual(pane.log, ["press 0 15,20", "press 1 1,10"])
        browser.view.close()
    }

    func testThePageTellsWhenItsWindowChanges() throws {
        let pane = Pane()
        HostWebViews.makePane = { pane }
        defer { HostWebViews.makePane = { nil } }
        let browser = Browser()
        defer { browser.view.close() }
        let page = try XCTUnwrap(HostWebViews.lastPage)
        page.windowChanged()
        XCTAssertEqual(browser.windows.count, 1)
    }

    func testAnEngineThatCantStartFailsEveryLoad() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("loom-web-\(Foundation.UUID().uuidString)")
        try Data().write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let browser = Browser(folder: file)
        defer { browser.view.close() }
        for page in ["one", "two"] {
            browser.load(page)
            browser.wait("failed other false")
            XCTAssertFalse(browser.take().contains("started"))
        }
    }

    func testClosingAtAnyTimeIsQuiet() {
        for delay in [0, 0.02, 0.1, 0.4] {
            let browser = Browser()
            browser.load("one")
            RunLoop.main.run(until: Date(timeIntervalSinceNow: delay))
            browser.view.close()
            _ = browser.take()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
            XCTAssertEqual(browser.log, [])
        }
    }
}
#endif
