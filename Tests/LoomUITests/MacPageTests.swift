import AppKit
import XCTest
import LoomApp
import LoomCompiler
import LoomCore
@testable import LoomUI

final class MacPageTests: XCTestCase, PageEvents {
    var readyCount = 0
    var tickets: [Ticket] = []
    var releases: [Ticket] = []
    var failures: [PageFailure] = []

    func ready(_ page: Page) { readyCount += 1 }
    func action(_ page: Page, name: String, arguments: [LoomApp.Value]) {}
    func needRows(_ page: Page, list: String, after: RowID?, limit: Int) {}
    func call(_ page: Page, request: Request, library: String, function: String, arguments: [LoomApp.Value]) {}
    func cancel(_ page: Page, request: Request) {}
    func mediaNeeded(_ page: Page, ticket: Ticket, source: String, request: MediaRequest) { tickets.append(ticket) }
    func mediaReleased(_ page: Page, ticket: Ticket) { releases.append(ticket) }
    func failed(_ page: Page, failure: PageFailure) { failures.append(failure) }

    private func drain() {
        let done = expectation(description: "window queue")
        DispatchQueue.main.async { done.fulfill() }
        wait(for: [done], timeout: 1)
    }

    private func fails(_ reason: PageFailure.Reason, _ body: @autoclosure () throws -> Void, line: UInt = #line) {
        XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(($0 as? PageFailure)?.reason, reason, line: line) }
    }

    @available(macOS 14.0, *)
    func testMacPageDestination() throws {
        let document = try LoomCompiler.compile("""
            state enabled = false
            VStack {
                Button("Notifications") { enabled = !enabled }
                Rect().fill(enabled ? .accent : .background).frame(width: 120, height: 36)
            }.fillWidth().fillHeight()
            """)
        for theme in [LoomTheme.light, .dark] {
            for direct in [false, true] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = direct ? "preferences" : "another"
                var mounted: LoomPlatformView?
                let destination = LoomView.destination(id: "preferences", document: document, context: context,
                                                       frame: CGRect(x: 0, y: 0, width: 240, height: 160), trust: .app) { (host: LoomPlatformView) in mounted = host }
                let page = try LoomApp.open(document: "preferences", in: destination, values: [:], environment: .init(), events: self)
                let host = try XCTUnwrap(mounted)
                let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
                window.isReleasedWhenClosed = false
                window.contentView = host
                defer { window.close() }
                host.layoutSubtreeIfNeeded()
                (host as? LoomView)?.updateNow()
                let session = try XCTUnwrap((host as? LoomMacPageView)?.session ?? (host as? LoomView)?.runtime)
                XCTAssertEqual(host is LoomMacPageView, direct)
                if direct { XCTAssertNil(session.root); XCTAssertTrue(host.subviews.isEmpty) }
                let count = readyCount
                drain()
                XCTAssertEqual(readyCount, count + 1)
                let root = try XCTUnwrap(host.layer)
                let native = (scale: CGFloat(2), space: CGColorSpaceCreateDeviceRGB())
                let before = try XCTUnwrap(LoomLayerSnapshot.image(of: root, native: native)?.dataProvider?.data as Data?)
                try page.set(["enabled": .bool(true)])
                host.layoutSubtreeIfNeeded()
                (host as? LoomView)?.updateNow()
                XCTAssertEqual(session.value(of: "enabled"), .bool(true))
                let after = try XCTUnwrap(LoomLayerSnapshot.image(of: root, native: native)?.dataProvider?.data as Data?)
                XCTAssertNotEqual(before, after)
                let button = try XCTUnwrap(host.accessibilityChildren()?.compactMap { $0 as? LoomAccessibilityElement }.first { $0.accessibilityLabel() == "Notifications" })
                XCTAssertFalse(button.accessibilityFrame().isEmpty)
                XCTAssertTrue(button.accessibilityPerformPress())
                XCTAssertEqual(session.value(of: "enabled"), .bool(false))
                host.setFrameSize(CGSize(width: 320, height: 240))
                try page.update(.init(direction: .rightToLeft, reducedMotion: true))
                XCTAssertEqual(host.userInterfaceLayoutDirection, .rightToLeft)
                XCTAssertTrue(failures.isEmpty)
                page.close()
                if direct {
                    XCTAssertNil(session.handle)
                    XCTAssertFalse(button.accessibilityPerformPress())
                }
                fails(.stale, try page.set([:]))
            }
        }
    }
    @available(macOS 14.0, *)
    func testMacPageRefusesUntrustedDestinations() throws {
        let document = try LoomCompiler.compile("Text(\"page\")")
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "edit"
        for version: ((String) -> UInt64?)? in [nil, { _ in 1 }] {
            let destination = LoomView.destination(id: "edit", document: document, context: context, frame: .zero, trust: .untrusted,
                                                   mediaVersion: version) { (_: LoomPlatformView) in XCTFail("unexpected mount") }
            XCTAssertThrowsError(try LoomApp.open(document: "edit", in: destination, values: [:], environment: .init(), events: self)) {
                XCTAssertEqual(($0 as? PageFailure)?.reason, .refused)
            }
        }
    }
    @available(macOS 14.0, *)
    func testMacPageDeliversPictures() throws {
        let doc = try LoomCompiler.compile(#"Image("peer:1").frame(width: 30, height: 30)"#)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "photos"
        var host: LoomPlatformView?
        let destination = LoomView.destination(id: "photos", document: doc, context: context,
                                               frame: CGRect(x: 0, y: 0, width: 80, height: 80), trust: .app,
                                               mediaVersion: { $0 == "peer:1" ? 7 : nil }) { (view: LoomPlatformView) in host = view }
        let page = try LoomApp.open(document: "photos", in: destination, values: [:], environment: .init(), events: self)
        XCTAssertTrue(host is LoomMacPageView)
        drain()
        XCTAssertEqual(tickets.count, 1)
        XCTAssertEqual(readyCount, 0)
        let ticket = try XCTUnwrap(tickets.first)
        let root = try XCTUnwrap(host?.layer)
        let native = (scale: CGFloat(2), space: CGColorSpaceCreateDeviceRGB())
        let before = try XCTUnwrap(LoomLayerSnapshot.image(of: root, native: native)?.dataProvider?.data as Data?)
        let pixels = Data([0, 0, 255, 255])
        fails(.stale, try page.deliver(ticket, result: .success(Media(width: 1, height: 1, stride: 4, format: .premultipliedBGRA8, version: 6, pixels: pixels))))
        try page.deliver(ticket, result: .success(Media(width: 1, height: 1, stride: 4, format: .premultipliedBGRA8, version: 7, pixels: pixels)))
        let after = try XCTUnwrap(LoomLayerSnapshot.image(of: root, native: native)?.dataProvider?.data as Data?)
        XCTAssertNotEqual(before, after)
        XCTAssertEqual(readyCount, 1)
        page.close()
        XCTAssertEqual(releases.count, 1)
        XCTAssertTrue(releases.first === ticket)
    }
    @available(macOS 14.0, *)
    func testApplicationPageMountsDecodedImage() throws {
        let doc = try LoomCompiler.compile("""
            state key = 1
            on show() { emit("seen", key) }
            Image("avatar").frame(width: 30, height: 30)
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "photos"
        let images = LoomSnapshotImages()
        let image = try XCTUnwrap(LoomBitmap.image([0, 0, 255, 255], width: 1, height: 1, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB()))
        images.set(image, for: "avatar")
        let app = LoomApplicationPage(id: "photos", document: doc, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 90, height: 90), images: images, trust: .app)
        XCTAssertNil(app.view)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        var ready = 0, seen: [LoomApp.Value] = []
        app.onReady = { ready += 1 }
        app.onFailure = { XCTFail(String(describing: $0)) }
        app.onEvent = { _, args in seen += args }
        app.startSources()
        drain()
        XCTAssertEqual(ready, 1)
        func containsImage(_ layer: CALayer) -> Bool {
            layer.contents as AnyObject? === image || layer.sublayers?.contains(where: containsImage) == true
        }
        XCTAssertTrue(containsImage(try XCTUnwrap(host.layer)))
        app.set(["key": .int(23)])
        XCTAssertTrue(app.handle("show"))
        XCTAssertEqual(seen, [.int(23)])
        app.page?.close()
    }

    @available(macOS 14.0, *)
    func testDirectPageHidesSecretAndProtectedGroupsWithoutAShield() throws {
        let document = try LoomCompiler.compile("""
            VStack {
                TextField("Password").secretField("pin").frame(width: 200, height: 30)
                Text("Private").preventsCapture()
                Text("Public")
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "protected"
        let app = LoomApplicationPage(id: "protected", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 120), trust: .app)
        defer { app.page?.close() }
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        app.startSources()
        host.layoutSubtreeIfNeeded()
        func guarded(_ layer: CALayer) -> Int {
            if NSStringFromClass(type(of: layer)).hasSuffix("LoomProtectedLayer") {
                XCTAssertTrue(layer.isHidden)
                return 1
            }
            return layer.sublayers?.reduce(0) { $0 + guarded($1) } ?? 0
        }
        XCTAssertEqual(guarded(try XCTUnwrap(host.layer)), 2)
    }

    @available(macOS 14.0, *)
    func testDirectTextMovingFromSRGBToP3AtTheSameScaleMatchesAFreshP3Window() throws {
        let document = try LoomCompiler.compile(##"Text("Colour").foreground("#FF7700").font(size: 22)"##)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "colour"
        let rect = CGRect(x: 0, y: 0, width: 180, height: 50)
        func pixels(start: NSColorSpace) throws -> Data {
            let window = NSWindow(contentRect: rect, styleMask: .borderless, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.colorSpace = start
            let app = LoomApplicationPage(id: "colour", document: document, context: context, initialState: [:], frame: rect, trust: .app)
            let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
            window.contentView = host
            defer { app.page?.close(); window.close() }
            app.startSources()
            let scale = window.backingScaleFactor
            func text() throws -> Data {
                host.layoutSubtreeIfNeeded()
                var layers = [try XCTUnwrap(host.layer)]
                while let layer = layers.popLast() {
                    if let label = layer as? CATextLayer, label.string as? String == "Colour" {
                        let space = LoomRasterSpace.of(host.window)
                        let image = try XCTUnwrap(LoomLayerSnapshot.image(of: label, native: (scale, space)))
                        let bytes = try XCTUnwrap(image.dataProvider?.data as Data?)
                        XCTAssertTrue(bytes.contains { $0 != 0 })
                        return bytes
                    }
                    layers += layer.sublayers ?? []
                }
                return try XCTUnwrap(nil as Data?, "No native text layer")
            }
            let initial = try text()
            if start == .displayP3 { return initial }
            window.colorSpace = .displayP3
            host.viewDidChangeBackingProperties()
            XCTAssertEqual(window.backingScaleFactor, scale)
            let moved = try text()
            XCTAssertNotEqual(initial, moved)
            return moved
        }
        XCTAssertEqual(try pixels(start: .sRGB), try pixels(start: .displayP3))
    }

    @available(macOS 14.0, *)
    func testDirectPageTilesTheThemePattern() throws {
        let document = try LoomCompiler.compile(#"Rect().gradient(type: "wallpaper", phase: 0).fillWidth().fillHeight()"#)
        let pattern = try XCTUnwrap(LoomBitmap.image([0, 0, 255, 255], width: 1, height: 1, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB()))
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "pattern"
        context.theme.wallpaper = .pattern(pattern, size: CGSize(width: 32, height: 32), colors: [.white], intensity: 50, rotation: 0)
        let app = LoomApplicationPage(id: "pattern", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 240, height: 100), trust: .app)
        app.startSources()
        var layers = [try XCTUnwrap(app.platformView.layer)]
        while let layer = layers.popLast() {
            if layer.contents as AnyObject? === pattern { return }
            layers += layer.sublayers ?? []
        }
        XCTFail("Missing theme pattern")
    }

    @available(macOS 14.0, *)
    func testDirectPageUsesTheStyledLettersOfMarkdownAndSpans() throws {
        let document = try LoomCompiler.compile("""
            VStack {
                Text("**Open** [the guide](guide)").markdown()
                Text(spans: [["text": "Prefix "], ["text": "Link", "link": "target"]])
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "links"
        let app = LoomApplicationPage(id: "links", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 240, height: 100), trust: .app)
        app.startSources()
        var layers = [try XCTUnwrap(app.platformView.layer)]
        var labels: [String] = []
        while let layer = layers.popLast() {
            if let label = (layer as? CATextLayer)?.string as? NSAttributedString {
                labels.append(label.string)
                let first = label.attribute(.foregroundColor, at: 0, effectiveRange: nil)
                let last = label.attribute(.foregroundColor, at: label.length - 1, effectiveRange: nil)
                XCTAssertNotEqual(first as? NSObject, last as? NSObject)
            }
            layers += layer.sublayers ?? []
        }
        XCTAssertEqual(labels.sorted(), ["Open the guide", "Prefix Link"])
    }

    @available(macOS 14.0, *)
    func testDirectPageUsesTheDocumentBackgroundAndTheCurrentRowFont() throws {
        let document = try LoomCompiler.compile("""
            meta background = "surface"
            VStack {
                Text("Row").font(.row)
                Text("Sized").font(size: 12)
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.theme.fontSizes["row"] = (14, "regular")
        context.platform.directPage = "list"
        let app = LoomApplicationPage(id: "list", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 300, height: 220), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        defer { app.page?.close() }
        app.startSources()
        for size in [CGFloat(14), 17] {
            if size == 17 {
                context.theme = .dark
                context.theme.fontSizes["row"] = (size, "medium")
                app.update(context: context, themeOnly: true)
            }
            host.layoutSubtreeIfNeeded()
            var layers = [try XCTUnwrap(host.layer)]
            var fonts = [String: CGFloat]()
            let surface = try XCTUnwrap(context.theme.colors["surface"])
            var painted = false
            while let layer = layers.popLast() {
                if layer.backgroundColor == surface { painted = true }
                if let text = layer as? CATextLayer, let label = text.string as? String { fonts[label] = text.fontSize }
                layers += layer.sublayers ?? []
            }
            XCTAssertTrue(painted)
            XCTAssertEqual(fonts, ["Row": size, "Sized": 12])
        }
    }

    @available(macOS 14.0, *)
    func testInsetPageTakesRowPressAndSearchInputAtItsSpokenFrames() throws {
        let document = try LoomCompiler.compile("""
            state query = ""
            state enabled = false
            ScrollView {
                VStack(spacing: 0) {
                    HStack { Text("Notifications") }.fillWidth().frame(height: 40).ripple(.accent)
                        .onTap { enabled = !enabled }.accessibility("Notifications", role: "button")
                    SearchField("Search", text: $query).id("search").fillWidth().frame(height: 30)
                    Rect().frame(height: 300)
                }.fillWidth()
            }.fillWidth().fillHeight()
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "options"
        let app = LoomApplicationPage(id: "options", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 300, height: 220), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { app.page?.close(); window.close() }
        var enabled: LoomApp.Value?
        host.onUpdate = { [weak app] _ in enabled = app?.value(of: "enabled") }
        app.startSources()
        host.setScrollInsets(top: 50, bottom: 12)
        host.layoutSubtreeIfNeeded()
        XCTAssertEqual(app.listHeight(measureOutside: nil), 370)
        for label in ["Notifications", "Search"] {
            host.layoutSubtreeIfNeeded()
            var items = host.accessibilityChildren() as? [LoomAccessibilityElement] ?? []
            for item in items { items += item.accessibilityChildren() as? [LoomAccessibilityElement] ?? [] }
            let item = try XCTUnwrap(items.first { $0.accessibilityLabel() == label }, label)
            let rect = window.convertFromScreen(item.accessibilityFrame())
            XCTAssertGreaterThanOrEqual(host.convert(rect, from: nil).minY, 50)
            let click = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: CGPoint(x: rect.midX, y: rect.midY),
                modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
            XCTAssertTrue(host.acceptsFirstMouse(for: click))
            host.mouseDown(with: click)
            host.mouseUp(with: click)
        }
        XCTAssertEqual(host.session.value(of: "enabled"), .bool(true))
        XCTAssertEqual(enabled, .bool(true))
        host.insertText("language", replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(host.session.value(of: "query"), .string("language"))
    }

    @available(macOS 14.0, *)
    func testMacPageInputClientRangesCommandsAndGeometry() throws {
        let document = try LoomCompiler.compile("""
            state name = ""
            TextField("Name", text: $name).id("name").frame(width: 230, height: 40)
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "edit"
        let app = LoomApplicationPage(id: "edit", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 80), trust: .app)
        let field = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = NSWindow(contentRect: field.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = field
        defer { app.page?.close(); window.close() }
        app.startSources()
        XCTAssertTrue(window.makeFirstResponder(field))
        XCTAssertTrue(field.send([.int(16), .string("name"), .int(0)]))
        let current = NSRange(location: NSNotFound, length: 0)
        field.insertText(NSAttributedString(string: "abc👋"), replacementRange: current)
        field.setMarkedText("漢", selectedRange: NSRange(location: 0, length: 1), replacementRange: NSRange(location: 1, length: 1))
        XCTAssertEqual(field.markedRange(), NSRange(location: 1, length: 1))
        field.unmarkText()
        var actual = current
        let part = field.attributedSubstring(forProposedRange: NSRange(location: 1, length: 32), actualRange: &actual)
        XCTAssertEqual(part?.string, "漢c👋")
        XCTAssertEqual(actual, NSRange(location: 1, length: 4))
        field.layoutSubtreeIfNeeded()
        let region = field.firstRect(forCharacterRange: NSRange(location: 0, length: 1), actualRange: &actual)
        XCTAssertEqual(actual, NSRange(location: 0, length: 1))
        XCTAssertGreaterThan(region.width, 1)
        XCTAssertLessThan(region.width, 30)
        XCTAssertGreaterThan(region.height, 1)
        XCTAssertEqual(field.characterIndex(for: CGPoint(x: region.maxX, y: region.midY)), 1)
        field.selectAll(nil)
        XCTAssertEqual(field.selectedRange(), NSRange(location: 0, length: 5))
        field.insertText("testing", replacementRange: current)
        field.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertEqual(field.selectedRange(), NSRange(location: 6, length: 1))
        field.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(field.session.value(of: "name"), .string("testin"))
        field.undo(nil)
        XCTAssertEqual(field.session.value(of: "name"), .string("testing"))
        field.redo(nil)
        XCTAssertEqual(field.session.value(of: "name"), .string("testin"))
    }

    @available(macOS 14.0, *)
    func testFirstPageEditorSkipsDisabledFieldsAndKeepsTheActiveSelection() throws {
        let document = try LoomCompiler.compile("""
            state name = ""
            state other = ""
            VStack {
                TextField("Disabled", text: $other).disabled(true)
                TextField("Name", text: $name).background("#FF0000").id("name")
                TextField("Other", text: $other).id("other")
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 }, nativeControls: [.textField], makeNativeControl: { _, _ in nil })
        context.platform.directPage = "fields"
        let app = LoomApplicationPage(id: "fields", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 320, height: 240), trust: .app)
        app.startSources()
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        XCTAssertTrue(app.platformView.hasTextInput)
        XCTAssertFalse(host.isEditable)
        XCTAssertTrue(app.platformView.firstTextInputResponder() === host)
        let current = NSRange(location: NSNotFound, length: 0)
        host.insertText("abc", replacementRange: current)
        XCTAssertEqual(app.value(of: "name"), .string("abc"))
        XCTAssertTrue(host.send([.int(16), .string("other"), .int(0)]))
        host.setMarkedText("あ", selectedRange: NSRange(location: 1, length: 0), replacementRange: current)
        XCTAssertTrue(app.platformView.firstTextInputResponder() === host)
        XCTAssertTrue(host.hasMarkedText())
        host.insertText("あ", replacementRange: current)
        XCTAssertEqual(app.value(of: "other"), .string("あ"))
        host.layoutSubtreeIfNeeded()
        var layers = [try XCTUnwrap(host.layer)]
        while let layer = layers.popLast() {
            XCTAssertNotEqual(layer.backgroundColor?.components, [1, 0, 0, 1])
            layers += layer.sublayers ?? []
        }
    }

    @available(macOS 14.0, *)
    func testMacPageComposesOnlyInTheFocusedField() throws {
        let doc = try LoomCompiler.compile("""
            state first = ""
            state last = ""
            VStack {
                TextField("First", text: $first).id("first").frame(width: 200, height: 40)
                TextField("Last", text: $last).id("last").frame(width: 200, height: 40)
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "edit"
        var host: LoomMacPageView?
        let destination = LoomView.destination(id: "edit", document: doc, context: context,
                                               frame: CGRect(x: 0, y: 0, width: 240, height: 120), trust: .app) { (view: LoomPlatformView) in host = view as? LoomMacPageView }
        let page = try LoomApp.open(document: "edit", in: destination, values: [:], environment: .init(), events: self)
        let field = try XCTUnwrap(host)
        defer { page.close() }
        let current = NSRange(location: NSNotFound, length: 0)
        XCTAssertTrue(field.send([.int(16), .string("first"), .int(0)]))
        field.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0), replacementRange: current)
        XCTAssertTrue(field.hasMarkedText())
        field.insertText("あ", replacementRange: current)
        XCTAssertEqual(field.session.value(of: "first"), .string("あ"))
        XCTAssertFalse(field.hasMarkedText())
        field.setMarkedText("b", selectedRange: NSRange(location: 1, length: 0), replacementRange: current)
        XCTAssertTrue(field.send([.int(16), .string("last"), .int(0)]))
        field.insertText("stale", replacementRange: current)
        XCTAssertEqual(field.session.value(of: "last"), .string(""))
        field.insertText("👋", replacementRange: current)
        XCTAssertEqual(field.selectedRange(), NSRange(location: 2, length: 0))
        field.layoutSubtreeIfNeeded()
        XCTAssertTrue(failures.isEmpty)
    }
}
