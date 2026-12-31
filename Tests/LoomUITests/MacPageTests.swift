import AppKit
import XCTest
import LoomApp
import LoomCompiler
import LoomCore
import LoomNavigation
@testable import LoomUI

private final class AppDrag: NSObject, LoomAppDragSource {
    let appDragToken = "token"
    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { .copy }
}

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

    private func context(_ theme: LoomTheme, _ page: String?) -> LoomUIContext {
        var context = LoomUIContext(theme: theme, localize: { $0 })
        context.platform.directPage = page
        return context
    }

    private func pixels(_ app: LoomApplicationPage) throws -> Data {
        app.platformView.updateNow()
        app.view?.waitForBackgroundWork()
        app.view?.rustPage?.prepareSnapshot()
        let image = try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(app.platformView.layer), native: (2, LoomRasterSpace.sRGB)))
        return try XCTUnwrap(image.dataProvider?.data as Data?)
    }

    private func assertBothPagesDrawAlike(_ id: String, _ document: Document, _ frame: CGRect, images: () -> LoomImageSource? = { nil }, line: UInt = #line,
                                          draw: ((LoomApplicationPage) throws -> [Data])? = nil) throws {
        for theme in [LoomTheme.light, .dark] {
            var pictures: [[Data]] = []
            for original in [true, false] {
                let app = LoomApplicationPage(id: id, document: document, context: context(theme, original ? "off" : nil), initialState: [:], frame: frame, images: images(), trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original, line: line)
                XCTAssertEqual(app.platformView is LoomMacPageView, !original, line: line)
                app.startSources()
                pictures.append(try draw?(app) ?? [pixels(app)])
            }
            for picture in pictures[0] { XCTAssertTrue(picture.contains { $0 != picture[0] }, line: line) }
            XCTAssertEqual(pictures[0], pictures[1], line: line)
        }
    }

    private func window(_ frame: CGRect, _ content: NSView) -> NSWindow {
        let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = content
        return window
    }

    private func fails(_ reason: PageFailure.Reason, _ body: @autoclosure () throws -> Void, line: UInt = #line) {
        XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(($0 as? PageFailure)?.reason, reason, line: line) }
    }

    @available(macOS 14.0, *)
    func testARowThatMovesOnADirectPageStartsItsMoveNow() throws {
        let document = try LoomCompiler.compile("""
            state loading = true
            HStack { Spacer(); Rect().fill(.accent).frame(width: 7, height: 12); if loading { Rect().frame(width: 60, height: 12) } }.fillWidth()
            """)
        let app = LoomApplicationPage(id: "row", document: document, context: context(.light, "row"), initialState: [:], frame: CGRect(x: 0, y: 0, width: 200, height: 40), trust: .app)
        let shown = window(CGRect(x: 0, y: 0, width: 200, height: 40), app.platformView)
        defer { shown.contentView = nil }
        app.platformView.structuralAnimation = 5
        app.startSources()
        app.platformView.updateNow()
        app.set(["loading": false])
        app.platformView.updateNow()
        var layers = [try XCTUnwrap(app.platformView.layer)], moves: [CAAnimation] = []
        while let layer = layers.popLast() {
            layers += layer.sublayers ?? []
            moves += layer.animationKeys()?.filter { $0.contains("translation") }.compactMap(layer.animation(forKey:)) ?? []
        }
        XCTAssertFalse(moves.isEmpty)
        for move in moves { XCTAssertEqual(move.beginTime, CACurrentMediaTime(), accuracy: 2) }
    }

    @available(macOS 14.0, *)
    func testAnInsetFromAnUpdateIsShownAndTheFirstRowsOpenWithoutAMove() throws {
        let document = try LoomCompiler.compile("""
            state ready = false
            ScrollView { VStack { if ready { Rect().fill(.accent).frame(height: 40).fillWidth().id("row") } } }.fillWidth().fillHeight()
            """)
        let app = LoomApplicationPage(id: "inset", document: document, context: context(.light, "inset"), initialState: [:], frame: CGRect(x: 0, y: 0, width: 200, height: 200), trust: .app)
        app.platformView.structuralAnimation = 5
        app.startSources()
        app.platformView.onUpdate = { [weak app] _ in app?.platformView.setScrollInsets(top: 50, bottom: 0) }
        app.set(["ready": true])
        let shown = window(CGRect(x: 0, y: 0, width: 200, height: 200), app.platformView)
        defer { shown.contentView = nil }
        app.platformView.needsLayout = true
        app.platformView.layoutSubtreeIfNeeded()
        let root = try XCTUnwrap(app.platformView.layer)
        var layers = [root], tops: [CGFloat] = []
        while let layer = layers.popLast() {
            layers += layer.sublayers ?? []
            if layer.bounds.size == CGSize(width: 200, height: 40) { tops.append(layer.convert(layer.bounds, to: root).minY) }
            XCTAssertEqual(layer.animationKeys() ?? [], [])
        }
        XCTAssertEqual(tops, [50])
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
                var mounted: LoomPlatformView?
                let destination = LoomView.destination(id: "preferences", document: document, context: context(theme, direct ? "preferences" : "another"),
                                                       frame: CGRect(x: 0, y: 0, width: 240, height: 160), trust: .app) { (host: LoomPlatformView) in mounted = host }
                let page = try LoomApp.open(document: "preferences", in: destination, values: [:], environment: .init(), events: self)
                let host = try XCTUnwrap(mounted)
                let window = self.window(host.frame, host)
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
    func testTheAppsOwnDragDropsOnAViewThatNamesIt() throws {
        let document = try LoomCompiler.compile(#"state note = ""; Rect().frame(width: 80, height: 40).dropKinds("app").onDrop { note = text }"#)
        for direct in [false, true] {
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = direct ? "drop" : "another"
            let app = LoomApplicationPage(id: "drop", document: document, context: context, initialState: [:],
                                          frame: CGRect(x: 0, y: 0, width: 80, height: 40), trust: .app)
            app.startSources()
            let host: NSView = app.platformView
            XCTAssertEqual(host is LoomMacPageView, direct)
            let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.contentView = host
            defer { window.close() }
            host.layoutSubtreeIfNeeded()
            app.platformView.updateNow()
            let drag = ShieldDraggingInfo(files: [], location: host.convert(CGPoint(x: 40, y: 20), to: nil), window: window)
            drag.draggingPasteboard.clearContents()
            drag.draggingPasteboard.setString("token", forType: .loomAppDrag)
            XCTAssertEqual(host.draggingEntered(drag), [], "another program can write the type, it has no source here")
            host.draggingExited(drag)
            drag.draggingSource = AppDrag()
            XCTAssertEqual(host.draggingEntered(drag), .copy)
            XCTAssertTrue(host.performDragOperation(drag))
            XCTAssertEqual(app.value(of: "note"), .string("token"))
        }
    }

    @available(macOS 14.0, *)
    func testMacPageRefusesUntrustedDestinations() throws {
        let document = try LoomCompiler.compile("Text(\"page\")")
        for version: ((String) -> UInt64?)? in [nil, { _ in 1 }] {
            let destination = LoomView.destination(id: "edit", document: document, context: context(.light, "edit"), frame: .zero, trust: .untrusted,
                                                   mediaVersion: version) { (_: LoomPlatformView) in XCTFail("unexpected mount") }
            XCTAssertThrowsError(try LoomApp.open(document: "edit", in: destination, values: [:], environment: .init(), events: self)) {
                XCTAssertEqual(($0 as? PageFailure)?.reason, .refused)
            }
        }
    }
    @available(macOS 14.0, *)
    func testMacPageDeliversPictures() throws {
        let doc = try LoomCompiler.compile(#"Image("peer:1").frame(width: 30, height: 30)"#)
        var host: LoomPlatformView?
        let destination = LoomView.destination(id: "photos", document: doc, context: context(.light, "photos"),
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
    func testAccountHeaderAcceptsProvidersBeforeOrAfterMount() throws {
        let avatar = "settingsRoot:avatar:1:peer:2:letters:22"
        let libraries = LoomLibraries([LoomLibrary(name: "probe", summary: "Sidebar", functions: [
            LoomFunction("header", kind: .source, access: .app, summary: "Account"),
            LoomFunction("destination", kind: .source, access: .app, summary: "Selection")
        ])])
        var header, destination: ((LoomApp.Value) -> Void)?
        libraries.implementSource("probe.header") { _, _, send in header = send; return { header = nil } }
        libraries.implementSource("probe.destination") { _, _, send in destination = send; return { destination = nil } }
        let doc = try LoomCompiler.compile("""
            meta background = "clear"
            meta containerBackground = "listBackground"
            meta host = "SettingsUI.SettingsRootHost"
            import probe
            state header = nil from probe.header()
            state destination = nil from probe.destination()
            state selected = ""
            on change(name) { if name == "destination" { selected = destination.screen ?? "" } }
            VStack {
                if header != nil {
                    HStack {
                        Image(header.avatar).frame(width: 54, height: 54)
                        Media(header.video).frame(width: 54, height: 54)
                        if header.status != "" { Media(header.status).frame(width: 20, height: 20) }
                    }
                }
                Rect().frame(width: 120, height: 24).fill(selected == "settings.general" ? .accent : .background).id("general")
            }
            """, libraries: libraries, trust: .app)
        for (theme, late) in [(LoomTheme.light, false), (.light, true), (.dark, false), (.dark, true)] {
            var context = LoomUIContext(theme: theme, localize: { $0 })
            context.libraries = libraries
            let images = FakeImageSource()
            images.prefix = "settingsRoot:avatar:"
            images.synchronous = false
            var players: [String: TestPlayer] = [:]
            let layers: LoomHostedLayerFactory = { element in
                let player = TestPlayer(key: element.style.image)
                players[player.key] = player
                return player
            }
            let app = LoomApplicationPage(id: "header", document: doc, context: context,
                initialState: [:], frame: CGRect(x: 0, y: 0, width: 320, height: 120), images: late ? nil : images,
                layers: late ? nil : layers, trust: .app)
            let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
            app.onFailure = { XCTFail(String(describing: $0)) }
            app.startSources()
            if late {
                host.images = images
                host.hostedLayers = layers
                host.updateNow()
            }
            drain()
            try XCTUnwrap(header)(["avatar": .string(avatar), "status": "", "video": "settingsRootVideo:info:1"])
            drain()
            host.updateNow()
            let video = try XCTUnwrap(players["settingsRootVideo:info:1"])
            XCTAssertNotNil(video.layer.superlayer)
            drain()
            let request = try XCTUnwrap(images.loads.first)
            XCTAssertEqual(request.name, avatar)
            request.update(nil, false)
            XCTAssertEqual(images.live, 1)
            let photo = FakeImageSource.image("photo")
            request.update(photo, true)
            let status = "settingsRootStatus:2:1:4:1:5"
            let unselected = try XCTUnwrap(host.snapshot(id: "general", scale: 2))
            try XCTUnwrap(header)(["avatar": .string(avatar), "video": "settingsRootVideo:info:1", "status": .string(status)])
            try XCTUnwrap(destination)(["screen": "settings.general"])
            drain()
            host.updateNow()
            XCTAssertEqual(app.value(of: "selected"), .string("settings.general"))
            let selected = try XCTUnwrap(host.snapshot(id: "general", scale: 2))
            XCTAssertNotEqual(bytes(unselected), bytes(selected))
            let mark = try XCTUnwrap(players[status])
            XCTAssertNotNil(mark.layer.superlayer)
            XCTAssertNotNil(video.layer.superlayer)
            func showsPhoto(_ layer: CALayer) -> Bool {
                layer.contents as AnyObject? === photo || layer.sublayers?.contains(where: showsPhoto) == true
            }
            XCTAssertTrue(showsPhoto(try XCTUnwrap(host.layer)))
            app.page?.close()
            XCTAssertNil(mark.layer.superlayer)
            XCTAssertNil(video.layer.superlayer)
            XCTAssertEqual(images.cancelled, [avatar])
        }
    }

    @available(macOS 14.0, *)
    func testPageKeepsAnUnresolvedAvatarUntilThePeerAndPhotoArrive() throws {
        let document = try LoomCompiler.compile(#"VStack { Image("peer:1").frame(width: 44, height: 44) }"#)
        let images = FakeImageSource()
        images.synchronous = false
        let app = LoomApplicationPage(id: "peer", document: document, context: context(.light, "peer"), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 320, height: 120), images: images, trust: .app)
        app.onFailure = { XCTFail(String(describing: $0)) }
        app.onReady = { self.readyCount += 1 }
        app.startSources()
        drain()
        let load = try XCTUnwrap(images.loads.first)
        XCTAssertEqual(load.size, CGSize(width: 44, height: 44))
        XCTAssertEqual(load.scale, 2)
        load.update(nil, false)
        XCTAssertEqual(images.live, 1)
        XCTAssertEqual(readyCount, 0)
        let initials = FakeImageSource.image("initials"), photo = FakeImageSource.image("photo")
        load.update(initials, false)
        var layers = [try XCTUnwrap(app.platformView.layer)], avatar: CALayer?
        while let layer = layers.popLast() {
            if layer.contents as AnyObject? === initials { avatar = layer }
            layers += layer.sublayers ?? []
        }
        let mounted = try XCTUnwrap(avatar)
        load.update(photo, true)
        XCTAssertTrue(mounted.contents as AnyObject? === photo)
        XCTAssertEqual(readyCount, 1)
        app.page?.close()
        load.update(initials, false)
        XCTAssertFalse(mounted.contents as AnyObject? === initials)
        XCTAssertEqual(images.cancelled, ["peer:1"])
    }

    @available(macOS 14.0, *)
    func testScrollThumbHandsItsFadeToTheLayer() throws {
        let doc = try LoomCompiler.compile(#"ScrollView { List(spacing: 0) { for i in range(60) key i { Rect().fill(.accent).frame(width: 90, height: 40) }.rowHeight(40) } }.fillWidth().fillHeight()"#)
        let app = LoomApplicationPage(id: "scroll", document: doc, context: context(.light, "scroll"), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 100, height: 80), trust: .app)
        defer { app.page?.close() }
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        app.startSources()
        host.updateNow()
        let turn = try XCTUnwrap(host.session.pointer([3, 30, 40, 0, -60, 0, 0, true, 0, false, 0, -60, 0, 1],
                                                    window: .zero, flags: 0, time: CACurrentMediaTime()))
        XCTAssertTrue(turn.changed)
        host.needsLayout = true
        host.updateNow()
        var layers = [try XCTUnwrap(host.layer)]
        while let layer = layers.popLast() {
            if let fade = layer.animation(forKey: "opacity") as? CAKeyframeAnimation {
                XCTAssertEqual(layer.frame.width, LoomScrollIndicator.style?.width ?? 3)
                XCTAssertGreaterThan(layer.frame.minY, 0)
                XCTAssertEqual(fade.values as? [Double], [1, 0])
                XCTAssertEqual(fade.duration, LoomScrollIndicator.fadeTime(style: LoomScrollIndicator.style))
                return
            }
            layers += layer.sublayers ?? []
        }
        XCTFail("Missing scroll thumb")
    }

    func testNamedTrackPlaysOnceOnEitherMount() throws {
        let doc = try LoomCompiler.compile(#"Rect().frame(width: 10, height: 10).id("fade").keyframes(opacity: [1, 0], duration: 1)"#)
        for direct in [false, true] {
            let app = LoomApplicationPage(id: "motion", document: doc, context: .init(theme: .light, localize: { $0 }),
                initialState: [:], frame: CGRect(x: 0, y: 0, width: 30, height: 30), trust: .app, mountsPlatformView: direct)
            app.startSources()
            app.platformView.updateNow()
            XCTAssertEqual(app.view == nil, direct)
            let target = CALayer()
            XCTAssertFalse(app.platformView.playKeyframes(of: "absent", onto: target))
            XCTAssertTrue(app.platformView.playKeyframes(of: "fade", onto: target))
            XCTAssertFalse((target.animationKeys() ?? []).isEmpty)
            XCTAssertTrue(app.view?.keyframeMirrors.isEmpty ?? true)
        }
    }

    @available(macOS 14.0, *)
    func testApplicationPicturesFollowTheSource() throws {
        let doc = try LoomCompiler.compile(#"VStack { Image("peer:1").frame(width: 30, height: 20) }"#)
        for direct in [true, false] {
            let first = FakeImageSource(), next = FakeImageSource()
            first.synchronous = false
            let app = LoomApplicationPage(id: "photos", document: doc, context: context(.light, direct ? "photos" : "other"), initialState: [:],
                                          frame: CGRect(x: 0, y: 0, width: 90, height: 90), images: first, trust: .app)
            app.startSources()
            XCTAssertEqual(app.view == nil, direct)
            app.platformView.updateNow()
            drain()
            let root = try XCTUnwrap(app.platformView.layer)
            func shows(_ image: CGImage, in layer: CALayer) -> Bool {
                layer.contents as AnyObject? === image || layer.sublayers?.contains { shows(image, in: $0) } == true
            }
            let load = try XCTUnwrap(first.loads.last)
            XCTAssertEqual(load.name, "peer:1")
            XCTAssertEqual(load.size, CGSize(width: 30, height: 20))
            if direct { XCTAssertEqual(load.scale, 2) }
            let a = FakeImageSource.image("a"), b = FakeImageSource.image("b")
            load.update(a, false)
            XCTAssertTrue(shows(a, in: root))
            load.update(nil, false)
            load.update(b, true)
            XCTAssertTrue(shows(b, in: root))
            XCTAssertEqual(first.loads.count, 1)
            app.platformView.images = next
            app.platformView.updateNow()
            drain()
            XCTAssertEqual(first.cancelled, ["peer:1"], "direct = \(direct)")
            XCTAssertEqual(next.loads.count, 1)
            load.update(a, false)
            XCTAssertTrue(shows(FakeImageSource.image("peer:1"), in: root))
            app.platformView.images = nil
            app.platformView.updateNow()
            drain()
            XCTAssertEqual(next.cancelled, ["peer:1"], "direct = \(direct)")
        }
    }

    @available(macOS 14.0, *)
    func testProvidedPicturesLookLikeTheOriginalPageInEveryMode() throws {
        let doc = try LoomCompiler.compile("""
            HStack(spacing: 4) {
                Image("peer:plain").frame(width: 30, height: 30)
                for mode in ["fit", "fill", "center", "stretch"] { Image("peer:\\(mode)").contentMode(mode).frame(width: 30, height: 30).id(mode) }
                Image("peer:tint").tint(.accent).frame(width: 30, height: 30)
                Image("peer:gray").tint(.accent).contentMode("fill").frame(width: 30, height: 20).cornerRadius(6)
            }
            """)
        let red: [UInt8] = [0, 0, 255, 255], blue: [UInt8] = [255, 0, 0, 255]
        let row = Array(repeatElement(red, count: 20).joined()) + Array(repeatElement(blue, count: 20).joined())
        let wide = try XCTUnwrap(LoomBitmap.image(Array(repeatElement(row, count: 10).joined()), width: 40, height: 10, bytesPerRow: 160, space: LoomRasterSpace.sRGB))
        var images = FakeImageSource()
        try assertBothPagesDrawAlike("pictures", doc, CGRect(x: 0, y: 0, width: 260, height: 60), images: {
            images = FakeImageSource()
            images.synchronous = false
            return images
        }) { app in
            app.platformView.updateNow()
            self.drain()
            XCTAssertEqual(images.loads.count, 7)
            images.loads.forEach { $0.update(wide, false) }
            app.view?.rustPage?.prepareSnapshot()
            let image = try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(app.platformView.layer), native: (2, LoomRasterSpace.sRGB)))
            return [try XCTUnwrap(image.dataProvider?.data as Data?)]
        }
    }

    @available(macOS 14.0, *)
    func testDirectPageTakesFocusOnlyWhenTheDocumentAcceptsIt() throws {
        for accepts in [true, false] {
            let document = try LoomCompiler.compile("""
                \(accepts ? "" : "meta acceptsFocus = false")
                state presses = 0
                state query = ""
                VStack(spacing: 0) {
                    Rect().fill(.accent).frame(width: 200, height: 40).onTap { presses += 1 }
                    TextField("Search", text: $query).id("search").frame(width: 200, height: 40)
                }
                """)
            let app = LoomApplicationPage(id: "controls", document: document, context: context(.light, "controls"), initialState: [:],
                                          frame: CGRect(x: 0, y: 0, width: 200, height: 80), trust: .app)
            let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
            let window = self.window(host.frame, host)
            window.makeFirstResponder(nil)
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.layoutSubtreeIfNeeded()
            func click(_ id: String) throws {
                let rect = host.convert(try XCTUnwrap(host.pageRect(id: id, skipHidden: true) ?? CGRect(x: 0, y: 0, width: 200, height: 40)), to: nil)
                for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                    let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: CGPoint(x: rect.midX, y: rect.midY), modifierFlags: [], timestamp: 1,
                                                                 windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
                    if type == .leftMouseDown { host.mouseDown(with: event) } else { host.mouseUp(with: event) }
                }
                host.layoutSubtreeIfNeeded()
            }
            try click("")
            XCTAssertEqual(app.value(of: "presses"), .int(1))
            XCTAssertEqual(window.firstResponder === host, accepts)
            XCTAssertEqual(host.acceptsFirstResponder, accepts)
            try click("search")
            XCTAssertTrue(window.firstResponder === host)
            host.insertText("a", replacementRange: NSRange(location: NSNotFound, length: 0))
            XCTAssertEqual(app.value(of: "query"), .string("a"))
        }
    }

    @available(macOS 14.0, *)
    func testDirectPageWearsTheTokensOfTheDocument() throws {
        let doc = try LoomCompiler.compile("""
            meta tokens = ["accent": "#ff0000"]
            meta tokensState = "shades"
            state shades = [:]
            HStack(spacing: 4) {
                Image("star.fill").foreground(.accent).frame(width: 30, height: 30)
                Rect().fill(.accent).frame(width: 30, height: 30)
                Text("Round and round").foreground(.accent).frame(width: 90, height: 30).alongPath(rect: [2, 2, 86, 26], speed: 0)
            }
            """)
        try assertBothPagesDrawAlike("tokens", doc, CGRect(x: 0, y: 0, width: 200, height: 40)) { app in
            let shown = try [LoomApp.Value.record([:]), ["accent": "#00ff00"]].map { shades in
                app.set(["shades": shades])
                return try self.pixels(app)
            }
            XCTAssertNotEqual(shown[0], shown[1])
            return shown
        }
    }

    @available(macOS 14.0, *)
    func testDirectPageDrawsEverySpanWhereTheOriginalPageDoes() throws {
        let texts = [
            ##"Text { Span("  +5 ").badge(.accent).color(.accentText).size(11).weight("bold"); Span("  Counts 20%") }.font(size: 13)"##,
            ##"Text { Span("Marked").background("#ffcc00"); Span(" words") }"##,
            ##"Text { Span("Pill").pill("#ffcc00"); Span(" words") }"##,
            ##"Text(spans: [["text": "Quoted", "quote": ["color": "#ff0000"]]])"##,
            ##"Text(spans: [["text": "Star "], ["text": " ", "image": "star.fill"], ["text": " here"]])"##,
            ##"Text(spans: [["text": "Seen "], ["text": "hidden", "spoiler": true]])"##,
            ##"Text(spans: [["text": "Struck", "strike": true], ["text": " "], ["text": "under", "underline": true]])"##,
            ##"Text { Span("Bold ").weight("bold"); Span("mono ").mono(); Span("red").color("#ff0000").size(15) }.hoverColor(.accent)"##,
            ##"Text("Heavy").fontWeight(.bold).hoverColor(.accent)"##,
            ##"Text(spans: [["text": "12", "weight": "bold"]]).counter()"##,
            ##"Text("34").markdown().counter()"##,
            ##"Text("Mono 1111 words").monospaced()"##,
            ##"Text("11:11 to 08:08").monospaced("digits")"##,
            ##"Text("Starts later").firstLineIndent(20)"##,
            ##"Text("169 open").fontFeatures(["cv09", "ss01"])"##,
            ##"Text { Span("שלום ").weight("bold"); Span("עולם").link("t.me") }"##,
        ]
        let rows = texts.map { "HStack { \($0) }.frame(height: 24)" }.joined(separator: "\n")
        let document = try LoomCompiler.compile("VStack(alignment: .leading, spacing: 0) { \(rows) }.fillWidth().padding(h: 8)")
        for (theme, isMirrored) in [(LoomTheme.light, false), (.dark, true)] {
            let ink = try [true, false].map { original in
                let app = LoomApplicationPage(id: "spans", document: document, context: context(theme, original ? "off" : nil), initialState: [:],
                                              frame: CGRect(x: 0, y: 0, width: 200, height: 24 * texts.count), trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                app.startSources()
                try app.page?.update(.init(direction: isMirrored ? .rightToLeft : .leftToRight))
                let bytes = [UInt8](try pixels(app))
                return (0 ..< texts.count).map { row in
                    let columns = (0 ..< 400).filter { x in (0 ..< 48).contains { y in
                        let at = ((row * 48 + y) * 400 + x) * 4
                        return (0 ..< 3).contains { abs(Int(bytes[at + $0]) - Int(bytes[$0])) > 60 }
                    } }
                    return [columns.first ?? -99, columns.last ?? -99]
                }
            }
            for (row, (old, new)) in zip(ink[0], ink[1]).enumerated() {
                XCTAssertGreaterThan(old[1], old[0])
                for (a, b) in zip(old, new) { XCTAssertEqual(a, b, accuracy: 2, "\(texts[texts.count - 1 - row]) \(isMirrored)") }
            }
        }
    }

    @available(macOS 14.0, *)
    func testAPageTellsItsChangesOutsideAWindow() throws {
        let document = try LoomCompiler.compile("""
            state shown = 0
            Rect().fill(.accent).frame(width: 80, height: 40 + shown)
            """)
        for original in [true, false] {
            for frame in [CGRect(x: 0, y: 0, width: 80, height: 40), .zero] {
                let app = LoomApplicationPage(id: "observed", document: document, context: context(.light, original ? "off" : nil), initialState: [:], frame: frame, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                var seen: [LoomApp.Value?] = []
                app.startSources()
                app.platformView.updateNow()
                app.platformView.onUpdate = { [weak app] _ in seen.append(app?.value(of: "shown")) }
                for value in 1 ... 2 {
                    app.set(["shown": .int(value)])
                    drain()
                }
                XCTAssertEqual(seen, [.int(1), .int(2)], "\(original) \(frame)")
            }
        }
    }

    @available(macOS 14.0, *)
    func testDirectPageHearsAPressThatIsHeld() throws {
        let schedule = LoomView.scheduleLongPressWork
        var held: DispatchWorkItem?, delay = 0.0
        LoomView.scheduleLongPressWork = { (delay, held) = ($0, $1) }
        defer { LoomView.scheduleLongPressWork = schedule }
        let document = try LoomCompiler.compile("""
            state taps = 0
            state holds = 0
            Rect().fill(.accent).frame(width: 80, height: 40).onTap { taps += 1 }.onLongPress { holds += 1 }.longPressDelay(0)
            """)
        let app = LoomApplicationPage(id: "hold", document: document, context: context(.light, "hold"), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 80, height: 40), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = self.window(host.frame, host)
        defer { app.page?.close(); window.close() }
        app.startSources()
        host.layoutSubtreeIfNeeded()
        func mouse(_ type: NSEvent.EventType) throws -> NSEvent {
            try XCTUnwrap(NSEvent.mouseEvent(with: type, location: CGPoint(x: 40, y: 20), modifierFlags: [], timestamp: 1,
                                             windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
        }
        host.mouseDown(with: try mouse(.leftMouseDown))
        XCTAssertEqual(delay, 0)
        try XCTUnwrap(held).perform()
        XCTAssertEqual(app.value(of: "holds"), .int(1))
        host.mouseUp(with: try mouse(.leftMouseUp))
        XCTAssertEqual(app.value(of: "taps"), .int(0))
        held = nil
        host.mouseDown(with: try mouse(.leftMouseDown))
        host.mouseUp(with: try mouse(.leftMouseUp))
        XCTAssertEqual(held?.isCancelled, true)
        XCTAssertEqual(app.value(of: "taps"), .int(1))
    }

    @available(macOS 14.0, *)
    func testDirectPageRoutesKeysPastesAndShakesLikeTheOriginalPage() throws {
        let host = LoomLibrary(name: "host", summary: "", functions: [LoomFunction("pass", [], kind: .action, summary: "")])
        let libraries = LoomLibraries.standard.merged(with: LoomLibraries([host]))
        libraries.implementAction("host.pass") { _, call in (call.origin as? any LoomPageView)?.passEvent() }
        let document = try LoomCompiler.compile("""
            import host
            state last = ""
            state query = ""
            state taps = 0
            on key(name) { if name == "left" { host.pass() } else { last = name } }
            on fieldKey(name, id) { if name == "down" { last = id + name } else { host.pass() } }
            on paste(id, text) { if text == "keep" { host.pass() } else { last = id + text } }
            VStack(spacing: 0) {
                Rect().fill(.accent).frame(width: 200, height: 40).id("box").onTap { taps += 1 }
                TextField("Search", text: $query).id("search").frame(width: 200, height: 40)
            }
            """, libraries: libraries)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.libraries = libraries
        context.platform.directPage = "keys"
        context.nativeControls = [.textField]
        context.makeNativeControl = { _, _ in nil }
        let app = LoomApplicationPage(id: "keys", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 200, height: 80), trust: .app)
        let view = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = self.window(view.frame, view)
        defer { app.page?.close(); window.close() }
        app.startSources()
        view.layoutSubtreeIfNeeded()
        window.makeFirstResponder(view)

        func shaken() -> Int {
            var layers = view.layer.map { [$0] } ?? [], count = 0
            while let layer = layers.popLast() {
                if layer.animation(forKey: "position") != nil { count += 1; layer.removeAllAnimations() }
                layers += layer.sublayers ?? []
            }
            return count
        }
        XCTAssertNotNil(view.attachmentLayer(id: "box"))
        XCTAssertTrue(view.handleTaking("key", [.string("up")]))
        XCTAssertFalse(view.handleTaking("key", [.string("left")]))
        XCTAssertFalse(view.handleTaking("missing"))
        XCTAssertEqual(app.value(of: "last"), .string("up"))
        XCTAssertFalse(view.reservesNavigationKey("tab"))
        XCTAssertFalse(view.fieldKey("down", send: true))
        view.send([.int(5), .bool(true)])
        XCTAssertTrue(view.reservesNavigationKey("tab"))
        XCTAssertTrue(view.reservesNavigationKey("space"))
        XCTAssertFalse(view.reservesNavigationKey("up"))

        let beep = LoomView.beep
        var beeps = 0
        LoomView.beep = { beeps += 1 }
        defer { LoomView.beep = beep }
        view.shake(id: "missing", silent: true)
        view.shake(id: "box", silent: true)
        XCTAssertEqual(beeps, 0)
        XCTAssertGreaterThan(shaken(), 0)
        view.shakeWhole(id: "box")
        XCTAssertGreaterThan(shaken(), 0)
        XCTAssertEqual(beeps, 1)
        XCTAssertNil(view.focusedFieldId)
        XCTAssertNil(view.textInputResponder(id: "missing"))
        XCTAssertTrue(view.textInputResponder(id: "search") === view)
        view.shake(id: "search", silent: false)
        XCTAssertEqual(beeps, 2)
        XCTAssertEqual(view.focusedFieldId, "search")

        for name in ["tab", "space", "left"] { XCTAssertFalse(view.reservesNavigationKey(name)) }
        XCTAssertFalse(view.keyFieldTakes(123))
        XCTAssertTrue(view.fieldKey("down", send: true))
        XCTAssertFalse(view.fieldKey("up", send: true))
        XCTAssertEqual(app.value(of: "last"), .string("searchdown"))
        XCTAssertFalse(view.paste("keep"))
        XCTAssertTrue(view.paste("taken"))
        XCTAssertEqual(app.value(of: "last"), .string("searchtaken"))
        XCTAssertEqual(app.value(of: "query"), .string(""))
        XCTAssertFalse(view.hasEnteredText)
        func place(_ length: Int) -> CGRect {
            view.convert(window.convertFromScreen(view.firstRect(forCharacterRange: NSRange(location: 0, length: length), actualRange: nil)), from: nil)
        }
        let caret = place(0)
        XCTAssertEqual(caret.minX, 0, accuracy: 0.5)
        XCTAssertLessThan(caret.height, 24)
        XCTAssertEqual(caret.midY, 60, accuracy: 2)
        view.insertText("keep", replacementRange: NSRange(location: NSNotFound, length: 0))
        view.updateNow()
        XCTAssertEqual(place(1).minX, 0, accuracy: 0.5)
        XCTAssertEqual(place(1).height, caret.height)
        XCTAssertEqual(app.value(of: "query"), .string("keep"))
        XCTAssertTrue(view.hasEnteredText)
    }

    @available(macOS 14.0, *)
    func testHostFollowsTheFirstScrollOfBothPages() throws {
        let document = try LoomCompiler.compile("""
            state rows = range(40)
            state offset = 0
            VStack(spacing: 0) {
                Text("Title " + str(offset)).frame(height: 20)
                ScrollView { List(spacing: 0) { for row in rows key row { Rect().fill(.accent).frame(width: 100, height: 20) }.rowHeight(20) } }.id("list").fillWidth().fillHeight()
            }
            """)
        var told: [[CGFloat]] = [], places: [CGFloat] = []
        for original in [true, false] {
            let app = LoomApplicationPage(id: "scroll", document: document, context: context(.light, original ? "off" : "scroll"), initialState: [:],
                                          frame: CGRect(x: 0, y: 0, width: 200, height: 220), trust: .app)
            let host = try XCTUnwrap(app.platformView)
            XCTAssertEqual(app.view != nil, original)
            let window = self.window(host.frame, host)
            defer { app.page?.close(); window.close() }
            host.setScrollInsets(top: 30, bottom: 10)
            app.startSources()
            host.updateNow()
            var seen: [CGFloat] = []
            func note(_ scroll: any LoomScrollMetrics) {
                seen += [scroll.scrollOffset.y, scroll.contentSize.height, scroll.frame.height, scroll.contentInsetTop, scroll.contentInsetBottom]
            }
            note(try XCTUnwrap(host.pageScroll))
            host.followPageScroll { note($0); app.set(["offset": .double($0.scrollOffset.y)]) }
            for y in [120.0, 120, 400, 0] {
                host.scrollPage(to: y, animated: false)
                host.updateNow()
                XCTAssertFalse(!original && host.hasPendingUpdate)
            }
            told.append(seen)
            let wheel = try XCTUnwrap(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -30, wheel2: 0, wheel3: 0))
            wheel.location = CGPoint(x: -500, y: -500)
            let event = try XCTUnwrap(NSEvent(cgEvent: wheel))
            if let view = app.view { view.scrollWheel(with: event, scrolling: try XCTUnwrap(view.firstScroll())) } else { host.scrollWheel(with: event) }
            host.updateNow()
            XCTAssertEqual(host.pageScroll?.scrollOffset.y, 30, "\(original)")
            host.holdRows(in: "list", at: .init(key: .int(10), offset: 5))
            XCTAssertEqual(host.rowPosition(in: "list")?.key, .int(10))
            for (first, held) in [(-5, true), (-8, false)] {
                if !held { host.holdRows(in: "list", at: nil) }
                app.set(["rows": .list((first ..< 40).map { .int($0) })])
                host.updateNow()
                places.append(try XCTUnwrap(host.pageScroll).scrollOffset.y)
            }
        }
        XCTAssertEqual(places, [325, 385, 325, 385])
        XCTAssertEqual(told[0], [0, 840, 200, 30, 10, 120, 840, 200, 30, 10, 400, 840, 200, 30, 10, 0, 840, 200, 30, 10])
        XCTAssertEqual(told[1], told[0])
    }

    @available(macOS 14.0, *)
    func testBothPagesPassTheSameClicksToTheHost() throws {
        final class Box: LoomNativeControl {
            let view = NSView(), hitPolicy: LoomNativeHitPolicy
            init(_ policy: LoomNativeHitPolicy) { hitPolicy = policy }
            func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
        }
        let document = try LoomCompiler.compile("""
            state late = false
            ZStack(alignment: .topLeading) {
                Rect().fill(.accent).frame(width: 40, height: 40)
                Rect().fill(.clear).frame(width: 40, height: 40).margin(leading: 50).onTap { late = true }
                Media("native").frame(width: 40, height: 40).margin(leading: 100)
                Media("passing").frame(width: 40, height: 40).margin(leading: 150)
            }.frame(width: 200, height: 120, alignment: .topLeading)
            """)
        let points = [20.0, 70, 120, 170, 195].flatMap { x in [20.0, 90].map { CGPoint(x: x, y: $0) } }
        var answers: [[String]] = []
        for choice in ["off", "clicks"] {
            let app = LoomApplicationPage(id: "clicks", document: document, context: context(.light, choice), initialState: [:], frame: CGRect(x: 0, y: 0, width: 200, height: 120),
                                          media: { element, _ in Box(element.style.image == "passing" ? .none : .view) }, trust: .app)
            let host = try XCTUnwrap(app.platformView)
            XCTAssertEqual(app.view == nil, choice != "off")
            let below = NSView(frame: host.frame), root = NSView(frame: host.frame)
            root.addSubview(below)
            root.addSubview(host)
            let window = self.window(host.frame, root)
            defer { app.page?.close(); window.close() }
            var layouts = 0
            host.onHostLayout = { layouts += 1 }
            app.startSources()
            host.updateNow()
            host.needsLayout = true
            host.layoutSubtreeIfNeeded()
            XCTAssertGreaterThan(layouts, 0)
            XCTAssertEqual(host.measurePage(in: CGSize(width: 200, height: CGFloat.infinity)), CGSize(width: 200, height: 120))
            func hits() -> [String] {
                points.map { point in
                    let hit = root.hitTest(root.convert(host.convert(point, to: nil), from: nil))
                    return hit === host ? "page" : hit === below ? "below" : hit === root || hit == nil ? "none" : "native"
                }
            }
            var answer = hits()
            host.backgroundToken = "clear"
            host.passesThroughUnpainted = true
            answer += hits()
            host.claimsUnhandledHit = { $0.x > 190 }
            answer += hits()
            (host.claimsUnhandledHit, host.passesThroughUnpainted, host.passesThroughNonInteractive) = (nil, false, true)
            answer += hits()
            host.passesThroughNonInteractive = false
            host.hitTestRegions = [CGRect(x: 0, y: 0, width: 60, height: 60)]
            answer += hits()
            answers.append(answer)
        }
        XCTAssertEqual(answers[0], answers[1])
        XCTAssertEqual(Set(answers[0]), ["page", "below", "native"])
    }

    @available(macOS 14.0, *)
    func testContentAboveNativesStaysAboveTheMediaOfBothPages() throws {
        final class Box: LoomNativeControl {
            let view = NSView()
            init() { view.wantsLayer = true; view.layer?.backgroundColor = CGColor(srgbRed: 0, green: 1, blue: 0, alpha: 1) }
            func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
        }
        let document = try LoomCompiler.compile("""
            state taps = 0
            ZStack(alignment: .topLeading) {
                Media("native").frame(width: 80, height: 40)
                Rect().fill("#ff0000").frame(width: 40, height: 40).onTap { taps += 1 }.aboveNatives()
            }.frame(width: 80, height: 40, alignment: .topLeading)
            """)
        for choice in ["off", "above"] {
            let app = LoomApplicationPage(id: "above", document: document, context: context(.light, choice), initialState: [:], frame: CGRect(x: 0, y: 0, width: 80, height: 40),
                                          media: { _, _ in Box() }, trust: .app)
            let host = try XCTUnwrap(app.platformView)
            XCTAssertEqual(app.view == nil, choice != "off")
            let root = NSView(frame: host.frame)
            root.addSubview(host)
            let window = self.window(host.frame, root)
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.updateNow()
            app.view?.rustPage?.prepareSnapshot()
            window.displayIfNeeded()
            let surface = try XCTUnwrap(host.layer)
            let image = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: surface.sublayers ?? [], in: surface.bounds, relativeTo: surface, scale: 1)))
            for (x, red) in [(image.pixelsWide / 4, true), (image.pixelsWide * 3 / 4, false)] {
                let color = try XCTUnwrap(image.colorAt(x: x, y: image.pixelsHigh / 2))
                XCTAssertEqual([color.redComponent > 0.8, color.greenComponent > 0.8], [red, !red], "\(choice) \(x)")
            }
            XCTAssertTrue(root.hitTest(CGPoint(x: 20, y: 20)).map { $0.isDescendant(of: host) && !($0.superview === host && $0.layer?.backgroundColor?.components?[1] == 1) } == true, choice)
            XCTAssertTrue(root.hitTest(CGPoint(x: 60, y: 20))?.superview === host, choice)
        }
    }

    @available(macOS 14.0, *)
    func testHostedViewsKeepTheOrderOfTheDocumentOnBothPages() throws {
        final class Box: LoomNativeControl {
            let view = NSView(), hitPolicy: LoomNativeHitPolicy
            var updates = 0
            init(_ element: Element) {
                hitPolicy = element.style.image == "pass" ? .none : .view
                view.wantsLayer = true
                let level = CGFloat(element.style.image.utf8.reduce(0) { $0 &+ Int($1) } % 7) / 7
                view.layer?.backgroundColor = CGColor(srgbRed: level, green: 1 - level, blue: 0.4, alpha: 1)
            }
            func update(_ element: Element, theme: LoomTheme, animated: Bool) { updates += 1 }
        }
        final class Art: LoomHostedLayer {
            let layer = CALayer()
            func update(_ element: Element, size: CGSize, scale: CGFloat, space: LoomColorSpace, theme: LoomTheme) { layer.backgroundColor = theme.color(nil, default: "accent") }
        }
        let document = try LoomCompiler.compile("""
            meta nativesFollowPaintOrder = true
            meta aboveNativesInScrolls = true
            state order = ["one", "two"]
            state fade = 1.0
            ZStack(alignment: .topLeading) {
                Rect().fill(.secondary).frame(width: 240, height: 220)
                Rect().fill("#3060ff").frame(width: 60, height: 60).margin(leading: 5, top: 5).belowNatives()
                Media("under").frame(width: 90, height: 50).margin(leading: 10, top: 10)
                Media("pass").frame(width: 90, height: 50).margin(leading: 40, top: 20)
                Rect().fill("#00c0ff").frame(width: 24, height: 12).margin(leading: 80, top: 40)
                Media("layer:art").frame(width: 22, height: 22).margin(leading: 135, top: 4)
                Rect().fill("#ff2010").frame(width: 30, height: 30).margin(leading: 15, top: 15).onTap { fade = 1.0 }.aboveNatives()
                Media("raised").frame(width: 20, height: 40).margin(leading: 30, top: 25).aboveNatives()
                ZStack(alignment: .topLeading) { Media("clipped").frame(width: 80, height: 40) }.frame(width: 40, height: 40).margin(leading: 140, top: 30).cornerRadius(12).clip()
                ZStack(alignment: .topLeading) {
                    for name in order key name { Media(name).frame(width: 30, height: 30).margin(leading: name == "one" ? 190 : 205, top: name == "one" ? 10 : 20) }
                }.opacity(fade)
                ScrollView {
                    ZStack(alignment: .topLeading) {
                        Rect().fill("#806020").frame(width: 220, height: 300)
                        Media("scrolled").frame(width: 120, height: 70).margin(leading: 20, top: 40)
                        Rect().fill("#20c040").frame(width: 24, height: 20).margin(leading: 100, top: 50)
                        Rect().fill(.accent).cornerRadius(4).frame(width: 40, height: 24).margin(leading: 40, top: 60).onTap { fade = 1.0 }.aboveNatives()
                        Rect().fill("#ff2010").frame(width: 20, height: 20).margin(leading: 190, top: 170).id("low")
                    }.frame(width: 220, height: 300)
                }.frame(width: 220, height: 100).margin(leading: 10, top: 100)
            }.frame(width: 240, height: 220, alignment: .topLeading)
            """)
        let frame = CGRect(x: 0, y: 0, width: 240, height: 220)
        var first: [[Data]] = []
        for (theme, lifts) in [(LoomTheme.light, false), (.dark, false), (.light, true), (.dark, true)] {
            var pictures: [[Data]] = [], hits: [[String]] = []
            for choice in ["off", "order"] {
                var boxes: [String: Box] = [:]
                let app = LoomApplicationPage(id: "order", document: document, context: context(theme, choice), initialState: [:], frame: frame,
                                              media: { element, _ in let box = Box(element); boxes[element.style.image] = box; return box },
                                              layers: { $0.style.image == "layer:art" ? Art() : nil }, trust: .app)
                let host = try XCTUnwrap(app.platformView), root = NSView(frame: frame)
                XCTAssertEqual(app.view == nil, choice != "off")
                if let view = app.view { (view.nativesFollowPaintOrder, view.mediaFollowsScroll, view.aboveNativesInScrolls) = (true, true, true) }
                host.liftsContentOverMedia = lifts
                root.addSubview(host)
                let window = self.window(frame, root)
                defer { app.page?.close(); window.close() }
                app.startSources()
                var seen: [Data] = [], names: [String] = []
                func look() throws {
                    host.updateNow()
                    app.view?.waitForBackgroundWork()
                    app.view?.rustPage?.prepareSnapshot()
                    window.displayIfNeeded()
                    let layer = try XCTUnwrap(host.layer)
                    for scale in [1.0, 2] {
                        layer.sublayers?.forEach { $0.contentsScale = scale }
                        let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer.sublayers ?? [], in: layer.bounds, relativeTo: layer, scale: scale))
                        seen.append(try XCTUnwrap(image.dataProvider?.data as Data?))
                    }
                    for y in stride(from: 5.0, to: 220, by: 10) {
                        for x in stride(from: 5.0, to: 240, by: 10) {
                            let hit = root.hitTest(host.convert(CGPoint(x: x, y: y), to: root))
                            names.append(boxes.first { entry in hit?.isDescendant(of: entry.value.view) == true }?.key ?? (hit == nil ? "" : "page"))
                        }
                    }
                }
                try look()
                app.set(["order": .list([.string("two"), .string("one")]), "fade": .double(0.4)])
                try look()
                XCTAssertTrue(host.reveal(id: "low", animated: false, flash: false))
                try look()
                let updates = boxes.mapValues(\.updates)
                app.set(["fade": .double(0.4)])
                host.needsLayout = true
                host.updateNow()
                XCTAssertEqual(boxes.mapValues(\.updates), updates)
                XCTAssertEqual(Set(boxes.keys), ["under", "pass", "raised", "clipped", "one", "two", "scrolled"])
                pictures.append(seen)
                hits.append(names)
            }
            for (index, (old, new)) in zip(pictures[0], pictures[1]).enumerated() {
                XCTAssertEqual(old.count, new.count)
                XCTAssertEqual(zip(old, new).filter { abs(Int($0) - Int($1)) > 1 }.count, 0, "\(theme.isDark) \(lifts) \(index)")
            }
            XCTAssertEqual(Set(pictures[1]).count, pictures[1].count)
            first.append(pictures[1])
            XCTAssertEqual(hits[0], hits[1])
            XCTAssertEqual(Set(hits[1]), ["page", "under", "raised", "clipped", "one", "two", "scrolled"])
        }
        XCTAssertNotEqual(first[0], first[1])
        XCTAssertNotEqual(first[2], first[3])
        XCTAssertNotEqual(first[0], first[2])
    }

    @available(macOS 14.0, *)
    func testAFlightLandsTheSameWayOnBothPages() throws {
        let document = try LoomCompiler.compile("""
            state rows = [1]
            state got = []
            state ghost = ""
            VStack(alignment: .leading, spacing: 10) {
                for k in rows key k {
                    ZStack(alignment: .topLeading) {
                        Rect().fill("#208040").frame(width: 120 + k * 10, height: 40)
                        Image("cover").frame(width: 24, height: 24).margin(leading: 4, top: 8)
                        Text("row \\(k)").margin(leading: 40, top: 10)
                        if k == 2 && ghost != "" { Image(ghost).frame(width: 20, height: 20).margin(leading: 100, top: 10) }
                    }.frame(width: 120 + k * 10, height: 40, alignment: .topLeading).margin(leading: 60)
                        .flightTarget("send", hold: 0.25, standIn: true)
                        .onFlight { got = got + [mergeRecord(landing, ["k": k, "ghost": "", "since": 0])]; ghost = landing.ghost }
                        .id("row\\(k)")
                }
            }.frame(width: 300, height: 160, alignment: .topLeading)
            """)
        let covers = FakeImageSource()
        (covers.prefix, covers.synchronous) = ("cover", false)
        let drawing = try XCTUnwrap(CGContext(data: nil, width: 20, height: 20, bitsPerComponent: 8, bytesPerRow: 0, space: LoomRasterSpace.sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        drawing.setFillColor(CGColor(srgbRed: 0.9, green: 0.2, blue: 0.1, alpha: 1))
        drawing.fill(CGRect(x: 0, y: 0, width: 20, height: 10))
        drawing.setFillColor(CGColor(srgbRed: 0.1, green: 0.3, blue: 0.9, alpha: 1))
        drawing.fill(CGRect(x: 0, y: 10, width: 20, height: 10))
        let picture = try XCTUnwrap(drawing.makeImage())
        LoomFlights.reduceMotion = { false }
        defer { LoomFlights.reduceMotion = LoomFlights.defaultReduceMotion }
        for theme in [LoomTheme.light, .dark] {
            var pictures: [[Data]] = [], records: [LoomApp.Value?] = []
            for choice in ["off", "flight"] {
                let app = LoomApplicationPage(id: "flight", document: document, context: context(theme, choice), initialState: [:],
                                              frame: CGRect(x: 20, y: 30, width: 300, height: 160), images: covers, trust: .app)
                let host = try XCTUnwrap(app.platformView), root = NSView(frame: CGRect(x: 0, y: 0, width: 340, height: 220))
                XCTAssertEqual(app.view == nil, choice != "off")
                root.wantsLayer = true
                root.addSubview(host)
                let window = self.window(root.frame, root)
                defer { LoomFlights.cancel("send", in: window, animated: false); app.page?.close(); window.close() }
                app.startSources()
                var seen: [Data] = []
                func look() throws {
                    host.updateNow()
                    app.view?.waitForBackgroundWork()
                    app.view?.rustPage?.prepareSnapshot()
                    window.displayIfNeeded()
                    for scale in [1.0, 2] {
                        let image = try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(root.layer), native: (scale, LoomRasterSpace.sRGB)))
                        seen.append(try XCTUnwrap(image.dataProvider?.data as Data?))
                    }
                }
                try look()
                XCTAssertTrue(LoomFlights.launch(LoomFlightLaunch(id: "send", frame: CGRect(x: 10, y: 5, width: 80, height: 20), cornerRadius: 6, snapshot: picture,
                                                                  anchors: ["text": CGPoint(x: 30, y: 12)], timeout: 5), in: window))
                host.needsLayout = true
                host.updateNow()
                XCTAssertEqual(app.value(of: "got"), .list([]), "a target present at launch is not a new arrival")
                app.set(["rows": .list([.int(1), .int(2)])])
                try look()
                XCTAssertFalse(LoomFlights.isPending("send", in: window))
                let landing = try XCTUnwrap(LoomFlights.landings.first { $0.record.window === window })
                XCTAssertFalse(landing.host.layer?.sublayers?.isEmpty ?? true)
                XCTAssertNil(host.snapshot(id: "row2", scale: 1))
                XCTAssertNotNil(host.snapshot(id: "row1", scale: 1))
                records.append(app.value(of: "got"))
                let landed = expectation(description: "landed")
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { landed.fulfill() }
                wait(for: [landed], timeout: 5)
                XCTAssertFalse(LoomFlights.isActive("send", in: window))
                XCTAssertNil(landing.host.superview)
                XCTAssertNotNil(host.snapshot(id: "row2", scale: 1))
                try look()
                pictures.append(seen)
            }
            guard case let .list(got)? = records[1] else { return XCTFail("no landing") }
            XCTAssertEqual(got.count, 1)
            XCTAssertEqual(records[0], records[1])
            for (index, (old, new)) in zip(pictures[0], pictures[1]).enumerated() {
                XCTAssertEqual(old.count, new.count)
                XCTAssertEqual(zip(old, new).filter { abs(Int($0) - Int($1)) > 1 }.count, 0, "\(theme.isDark) \(index)")
            }
            XCTAssertNotEqual(pictures[1][0], pictures[1][2])
        }
    }

    @available(macOS 14.0, *)
    func testAPageUnderAnotherViewDoesNotHover() throws {
        let document = try LoomCompiler.compile("""
            state hovered = false
            Rect().fill(.accent).frame(width: 80, height: 40).onHover { hovered = hovering }
            """)
        for choice in ["off", "hover"] {
            let app = LoomApplicationPage(id: "hover", document: document, context: context(.light, choice), initialState: [:], frame: CGRect(x: 0, y: 0, width: 80, height: 40), trust: .app)
            let host = try XCTUnwrap(app.platformView), root = NSView(frame: host.frame), cover = NSView(frame: host.frame)
            XCTAssertEqual(app.view == nil, choice != "off")
            root.addSubview(host)
            let window = self.window(host.frame, root)
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.updateNow()
            var seen: [LoomApp.Value?] = []
            for (covered, time) in [(false, 1.0), (true, 2), (false, 3)] {
                if covered { root.addSubview(cover) } else { cover.removeFromSuperview() }
                host.mouseMoved(with: try XCTUnwrap(NSEvent.mouseEvent(with: .mouseMoved, location: CGPoint(x: 40, y: 20), modifierFlags: [], timestamp: time,
                                                                      windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 0, pressure: 0)))
                host.updateNow()
                seen.append(app.value(of: "hovered"))
            }
            XCTAssertEqual(seen, [.bool(true), .bool(false), .bool(true)], choice)
        }
    }

    @available(macOS 14.0, *)
    func testAnInactiveWindowPausesTheDirectPageAndAMenuKnowsItsEvent() throws {
        let host = LoomLibrary(name: "host", summary: "", functions: [LoomFunction("menu", [], kind: .action, summary: "")])
        let libraries = LoomLibraries.standard.merged(with: LoomLibraries([host]))
        let document = try LoomCompiler.compile("""
            import host
            HStack(spacing: 0) {
                Circle().fill(.accent).frame(width: 40, height: 40).keyframes(scale: [1, 0.5], duration: 1, repeat: true).id("dot")
                Rect().fill(.accent).frame(width: 40, height: 40).onMenu { host.menu() }
            }
            """, libraries: libraries)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.libraries = libraries
        context.platform.directPage = "pause"
        var events: [NSEvent?] = []
        libraries.implementAction("host.menu") { _, call in events.append((call.origin as? any LoomPageView)?.menuEvent) }
        let app = LoomApplicationPage(id: "pause", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 80, height: 40), trust: .app)
        let view = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = self.window(view.frame, view)
        defer { app.page?.close(); window.close() }
        app.startSources()
        view.updateNow()
        func held() -> Bool {
            var layers = [view.layer], paused = false
            while let layer = layers.popLast() as? CALayer { paused = paused || layer.speed == 0; layers += layer.sublayers ?? [] }
            return paused
        }
        func loops(_ layer: CALayer) -> Bool { layer.animationKeys()?.isEmpty == false || layer.sublayers?.contains(where: loops) == true }
        let deadline = Date().addingTimeInterval(2)
        while !loops(try XCTUnwrap(view.layer)), Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.02)); view.needsLayout = true; view.updateNow() }
        XCTAssertTrue(loops(try XCTUnwrap(view.layer)))
        XCTAssertFalse(window.isKeyWindow)
        XCTAssertFalse(held())
        view.pausesWhenInactive = true
        XCTAssertTrue(held())
        view.pausesWhenInactive = false
        XCTAssertFalse(held())
        let press = try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: CGPoint(x: 60, y: 20), modifierFlags: [], timestamp: 1,
                                                     windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
        view.rightMouseDown(with: press)
        XCTAssertEqual(events, [press])
        XCTAssertNil(view.menuEvent)
    }

    @available(macOS 14.0, *)
    func testHostsTakePressesFromBothPages() throws {
        let document = try LoomCompiler.compile("""
            state taps = 0
            state moved = 0.0
            Rect().fill(.accent).frame(width: 80, height: 40).onTap { taps += 1 }.onDrag { moved = dx }
            """)
        var answers: [[LoomApp.Value?]] = []
        for choice in ["off", "presses"] {
            let app = LoomApplicationPage(id: "presses", document: document, context: context(.light, choice), initialState: [:], frame: CGRect(x: 0, y: 0, width: 80, height: 40), trust: .app)
            let host = try XCTUnwrap(app.platformView), root = NSView(frame: host.frame)
            XCTAssertEqual(app.view == nil, choice != "off")
            root.addSubview(host)
            let window = self.window(host.frame, root)
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.updateNow()
            var time = 1.0, taken: [NSEvent.EventType] = []
            func send(_ kind: NSEvent.EventType, _ x: CGFloat) throws {
                time += 0.02
                let event = try XCTUnwrap(NSEvent.mouseEvent(with: kind, location: CGPoint(x: x, y: 20), modifierFlags: [], timestamp: time,
                                                             windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
                switch kind {
                case .leftMouseDown: host.mouseDown(with: event)
                case .leftMouseDragged: host.mouseDragged(with: event)
                case .leftMouseUp: host.mouseUp(with: event)
                default: host.rightMouseDown(with: event)
                }
                host.updateNow()
            }
            func press(to x: CGFloat) throws {
                try send(.leftMouseDown, 20)
                try send(.leftMouseDragged, x)
                try send(.leftMouseUp, x)
            }
            (host.onHostPrimaryPointer, host.onHostSecondaryPointer) = ({ event, _ in taken.append(event.type); return true }, { event, _ in taken.append(event.type); return true })
            try press(to: 60)
            try send(.rightMouseDown, 20)
            XCTAssertEqual(taken, [.leftMouseDown, .leftMouseDragged, .leftMouseUp, .rightMouseDown], choice)
            var answer = [app.value(of: "taps"), app.value(of: "moved")]
            (host.onHostPrimaryPointer, host.onHostSecondaryPointer) = (nil, nil)
            host.dragThreshold = 30
            try press(to: 30)
            answer += [app.value(of: "taps"), app.value(of: "moved")]
            host.dragThreshold = 2
            try press(to: 60)
            answer += [app.value(of: "taps"), app.value(of: "moved")]
            answers.append(answer)
            XCTAssertTrue(root.hitTest(CGPoint(x: 20, y: 20)) === host, choice)
            host.hostHitTest = { point, usual in point.x < 40 ? usual() : nil }
            XCTAssertTrue(root.hitTest(CGPoint(x: 20, y: 20)) === host, choice)
            XCTAssertTrue(root.hitTest(CGPoint(x: 60, y: 20)) === root, choice)
            host.horizontalScrollClaim = { $0.x < 40 }
            XCTAssertEqual([20.0, 60].map { (host as? any LoomHorizontalScrollConsumer)?.consumesHorizontalScroll(atWindowPoint: CGPoint(x: $0, y: 20)) }, [true, false], choice)
        }
        XCTAssertEqual(answers[0], answers[1])
        XCTAssertEqual(Array(answers[0].prefix(2)), [.int(0), .double(0)])
    }

    @available(macOS 14.0, *)
    func testDirectPageAnswersThemeSourcesDrawsBadgesAndReportsUpdatesWithoutAWindow() throws {
        let document = try LoomCompiler.compile("""
            import theme
            state badge = "3"
            state key = 0 from theme.key()
            state scale = 0.0 from theme.scale()
            state parts = nil from theme.components("accent")
            Text { Span(" " + badge + " ").badge("#ff0000").color(.accentText).size(11).weight("bold"); Span(" ") }.font(size: 13).frame(width: 60, height: 20).id("rating")
            """)
        for choice in ["off", "sources"] {
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = choice
            let app = LoomApplicationPage(id: "sources", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 60, height: 20), trust: .app)
            let host = try XCTUnwrap(app.platformView)
            defer { app.page?.close() }
            XCTAssertEqual(app.view == nil, choice != "off")
            app.startSources()
            host.updateNow()
            XCTAssertEqual(app.value(of: "key"), .int(host.theme.identity), choice)
            XCTAssertEqual(app.value(of: "scale"), host.loomBackingScale, choice)
            XCTAssertEqual(app.value(of: "parts"), host.loomColorComponents(.string("accent")), choice)
            XCTAssertNotNil(app.value(of: "parts")?.asList, choice)
            app.view?.rustPage?.prepareSnapshot()
            let image = try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(host.layer), native: (1, LoomRasterSpace.sRGB)))
            let bytes = try XCTUnwrap(image.dataProvider?.data as Data?)
            let red = stride(from: 0, to: bytes.count - 3, by: 4).filter { bytes[$0] < 60 && bytes[$0 + 1] < 60 && bytes[$0 + 2] > 200 }.count
            XCTAssertGreaterThan(red, 60, choice)
            var updates = 0
            host.onUpdate = { _ in updates += 1 }
            app.set(["badge": .string("4")])
            RunLoop.main.run(until: Date().addingTimeInterval(0.1))
            XCTAssertGreaterThan(updates, 0, choice)
            guard let direct = host as? LoomMacPageView else { continue }
            direct.apply(LoomApp.Environment(), context: LoomUIContext(theme: .dark, localize: { $0 }))
            XCTAssertEqual(app.value(of: "key"), .int(LoomTheme.dark.identity))
        }
    }

    @available(macOS 14.0, *)
    func testDirectPageRaisesTheSwitchLensAndFollowsTheWindowState() throws {
        let enabled = LoomControlLens.enabled
        LoomControlLens.enabled = { true }
        defer { LoomControlLens.enabled = enabled }
        let document = try LoomCompiler.compile("""
            state on = false
            VStack(spacing: 0) {
                Toggle(value: on).onTap { on = !on }.id("switch")
                ZStack {}.frame(width: 100, height: 40).backdrop(material: "light", followsWindow: true)
            }
            """)
        for choice in ["off", "window"] {
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = choice
            let app = LoomApplicationPage(id: "window", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 100, height: 80), trust: .app)
            let host = try XCTUnwrap(app.platformView), direct = host as? LoomMacPageView
            XCTAssertEqual(direct == nil, choice == "off")
            let renderer = try XCTUnwrap(direct?.renderer ?? app.view?.renderer)
            let window = NSWindow(contentRect: host.frame, styleMask: .titled, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.contentView = host
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.updateNow()
            XCTAssertTrue(renderer.windowInactive, choice)
            XCTAssertTrue(renderer.dustFrozen, choice)
            for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignMainNotification] {
                renderer.setWindowInactive(false)
                NotificationCenter.default.post(name: name, object: window)
                XCTAssertTrue(renderer.windowInactive, "\(choice) \(name.rawValue)")
            }
            guard let direct, LoomLensLayers.available else { continue }
            let place = try XCTUnwrap(host.pageRect(id: "switch", skipHidden: true))
            func press(_ type: NSEvent.EventType) throws -> NSEvent {
                try XCTUnwrap(NSEvent.mouseEvent(with: type, location: host.convert(CGPoint(x: place.midX, y: place.midY), to: nil), modifierFlags: [], timestamp: 1,
                                                 windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            }
            func lenses(_ count: Int) {
                let deadline = Date().addingTimeInterval(2)
                repeat { RunLoop.main.run(until: Date().addingTimeInterval(0.02)); host.needsLayout = true; host.updateNow() } while direct.thumbLenses.mounted.count != count && Date() < deadline
                XCTAssertEqual(direct.thumbLenses.mounted.count, count)
            }
            XCTAssertEqual(direct.thumbLenses.mounted.count, 0)
            host.mouseDown(with: try press(.leftMouseDown))
            lenses(1)
            host.mouseUp(with: try press(.leftMouseUp))
            lenses(0)
        }
    }

    @available(macOS 14.0, *)
    func testBothPagesAnswerSwipeAndHitQueries() throws {
        let document = try LoomCompiler.compile("""
            state page = 1
            VStack(spacing: 0) {
                Pager(selection: $page) { Rect().fill(.accent) Rect().fill(.separator) }.frame(width: 100, height: 40)
                ScrollView(.horizontal) { Rect().fill(.accent).frame(width: 300, height: 40) }.frame(width: 100, height: 40)
                Rect().fill(.accent).frame(width: 100, height: 40).id("tile").onDrag { page = 1 }
            }
            """)
        var answers: [[String]] = []
        for choice in ["off", "swipes"] {
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = choice
            let app = LoomApplicationPage(id: "swipes", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 100, height: 120), trust: .app)
            let host = try XCTUnwrap(app.platformView)
            XCTAssertEqual(app.view == nil, choice != "off")
            let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.contentView = host
            defer { app.page?.close(); window.close() }
            app.startSources()
            host.updateNow()
            var answer = ["\(host.pagerBlocksSwipeBack)"]
            for y in [20.0, 60, 100] {
                let point = CGPoint(x: 50, y: y)
                answer.append("\(host.ownsHorizontalSwipe(atWindowPoint: host.convert(point, to: nil)) { _ in 0 }) \(host.hitsHorizontalScroll(at: point)) \(host.hitsDrag(at: point)) \(host.hitID(at: point) { !$0.isEmpty } ?? "-")")
            }
            app.set(["page": .int(0)])
            host.updateNow()
            answer.append("\(host.pagerBlocksSwipeBack)")
            answers.append(answer)
        }
        XCTAssertEqual(answers[0], answers[1])
        XCTAssertEqual([answers[0].first, answers[0].last], ["true", "false"])
        XCTAssertTrue(answers[0][3].hasSuffix("true tile"))
    }

    @available(macOS 14.0, *)
    func testApplicationPageMountsDecodedImage() throws {
        let doc = try LoomCompiler.compile("""
            state key = 1
            on show() { emit("seen", key) }
            Image("avatar").frame(width: 30, height: 30)
            """)
        let images = LoomSnapshotImages()
        let image = try XCTUnwrap(LoomBitmap.image([0, 0, 255, 255], width: 1, height: 1, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB()))
        images.set(image, for: "avatar")
        let app = LoomApplicationPage(id: "photos", document: doc, context: context(.light, "photos"), initialState: [:],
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
    func testPageMountUsesTheWholeCompiledDocumentRegardlessOfItsName() throws {
        let plain = try LoomCompiler.compile(#"VStack { Text("Hello") Button("Done") {} }"#)
        let frame = CGRect(x: 0, y: 0, width: 260, height: 120)
        var context = self.context(.light, nil)
        func check(_ document: Document, _ direct: Bool, acceptsMount: Bool = true) {
            let app = LoomApplicationPage(id: "sample", document: document, context: context, initialState: [:], frame: frame, trust: .app, mountsPlatformView: acceptsMount)
            XCTAssertEqual(app.platformView is LoomMacPageView, direct)
            XCTAssertEqual(app.platformView is LoomView, !direct)
            app.page?.close()
        }
        check(plain, true)
        check(plain, false, acceptsMount: false)
        check(try LoomCompiler.compile("meta sections = \"pages\"\nText(\"Title\")"), true)
        check(try LoomCompiler.compile("state hidden = false\nVStack { if hidden { TextField(\"Pin\").secure(hidden) } }"), false)
        check(try LoomCompiler.compile(#"TextField("Credential").contentType("password")"#), false)
        check(try LoomCompiler.compile(#"TextField("Public").secure(false)"#), true)
        check(try LoomCompiler.compile(#"Button("Close") {}.glass(radius: 18)"#), true)
        check(try LoomCompiler.compile(#"HStack { Text("Rank") }.glass(radius: 10, look: "baked")"#), true)
        check(try LoomCompiler.compile("meta host = \"Test.Host\"\nmeta containerBackground = \"card\"\nText(\"Title\")"), true)
        context.platform.directPage = "off"
        check(plain, false)
    }

    @available(macOS 14.0, *)
    func testDirectSceneAndPhysicsReceiveGameKeysOnce() throws {
        for scene in [#"Scene3D(shadows: false) { Mesh(.box) }"#, #"""
        Physics(gravity: [0, 0]) {
            Sprite("hero", clip: "idle").frame(width: 20, height: 20).body(.platformer)
        }
        """#] {
            let assets = scene.hasPrefix("Physics") ? #"""
            import p2d
            pixels art(palette: ["a": "#ff0000"], size: [2, 2], data: "aa\naa")
            spritesheet hero(image: "art", frame: 2, clips: ["idle": ["frames": [0]]])
            """# : ""
            let document = try LoomCompiler.compile("""
            \(assets)
            state presses = []
            on key(name, down) { presses = presses + [[name, down]] }
            \(scene).frame(width: 120, height: 100)
            """)
            let app = LoomApplicationPage(id: "world", document: document, context: .init(theme: .light, localize: { $0 }),
                initialState: [:], frame: CGRect(x: 0, y: 0, width: 120, height: 100), trust: .app)
            defer { app.page?.close() }
            app.onFailure = { XCTFail(String(describing: $0)) }
            let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
            app.startSources()
            host.updateNow()
            for type in [NSEvent.EventType.keyDown, .keyUp] {
                let event = try XCTUnwrap(NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [], timestamp: 0,
                    windowNumber: 0, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13))
                if type == .keyDown { host.keyDown(with: event) } else { host.keyUp(with: event) }
            }
            XCTAssertEqual(host.session.value(of: "presses"), .list([.list(["w", true]), .list(["w", false])]))
        }
    }

    @available(macOS 14.0, *)
    func testDirectImageParticlesUseTheExistingEmitter() throws {
        let document = try LoomCompiler.compile("""
        state shown = true
        if shown {
            Particles(image: "star", birthRate: 20, lifetime: 1.5).frame(width: 82, height: 36)
        }
        """)
        var theme = LoomTheme.light
        let image = FakeImageSource.image("star")
        theme.images = { $0 == "star" ? image : nil }
        let app = LoomApplicationPage(id: "sparks", document: document, context: .init(theme: theme, localize: { $0 }),
            initialState: [:], frame: CGRect(x: 0, y: 0, width: 180, height: 80), trust: .app)
        defer { app.page?.close() }
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        app.onFailure = { XCTFail(String(describing: $0)) }
        app.startSources()
        host.updateNow()
        func sparks(_ layer: CALayer) -> CAEmitterLayer? {
            (layer as? CAEmitterLayer) ?? layer.sublayers?.lazy.compactMap(sparks).first
        }
        let root = try XCTUnwrap(host.layer)
        let emitter = try XCTUnwrap(sparks(root))
        XCTAssertEqual(emitter.bounds.size, CGSize(width: 82, height: 36))
        let cell = try XCTUnwrap(emitter.emitterCells?.first)
        XCTAssertTrue(cell.contents as AnyObject? === image)
        XCTAssertEqual(cell.birthRate, 20)
        app.set(["shown": false])
        host.updateNow()
        XCTAssertNil(sparks(root))
    }

    @available(macOS 14.0, *)
    func testDirectGlassMatchesTheOriginalSurfaceAndReleasesItsHost() throws {
        let document = try LoomCompiler.compile("""
        state shown = true
        ZStack {
            if shown {
                HStack {
                    Text("Label").frame(width: 84, height: 32).glass(radius: 14, tint: .accent, interactive: true)
                    Rect().frame(width: 68, height: 32).glass(radius: 16, look: "baked")
                }.glassGroup(spacing: 4)
            }
        }.fillWidth().fillHeight()
        """)
        let frame = CGRect(x: 0, y: 0, width: 220, height: 64)
        try assertBothPagesDrawAlike("glass", document, frame)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        let pane = try LoomCompiler.compile("Rect().fill(.accent).fillWidth().fillHeight()")
        let child = LoomView(document: pane)
        context.makeGlass = { _ in LoomDocumentModalView.HostedControl(view: child) }
        context.platform.directPage = nil
        let app = LoomApplicationPage(id: "glass", document: document, context: context, initialState: [:], frame: frame, trust: .app)
        defer { app.page?.close() }
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        autoreleasepool {
            app.startSources()
            host.updateNow()
            XCTAssertTrue(child.isDescendant(of: host))
            app.set(["shown": false])
            host.updateNow()
        }
        drain()
        XCTAssertFalse(child.isDescendant(of: host))
    }

    @available(macOS 14.0, *)
    func testDirectRowsKeepTheFirstVisibleKeyWhenPagesChangeAboveAndBelow() throws {
        let document = try LoomCompiler.compile("""
        state sections = ["rest": []]
        ScrollView {
            List(spacing: 0) {
                for row in sections.rest key row.id { Rect().frame(height: 40).fillWidth().id(row.id) }.rowHeight(40)
            }
        }.id("rows").fillHeight().fillWidth()
        """)
        let app = LoomApplicationPage(id: "list", document: document, context: context(.light, nil), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 160), trust: .app)
        app.startSources()
        let page = try XCTUnwrap(app.page)
        defer { page.close() }
        let view = try XCTUnwrap(app.platformView as? LoomMacPageView)
        func row(_ index: Int) -> Row { Row(key: "r\(index)", value: ["id": .string("r\(index)")]) }
        try page.replaceRows("sections.rest", after: nil, removing: [], inserting: (0..<20).map(row))
        view.updateRows(in: "rows", holding: nil, keepingOffset: false, animated: false)
        var moved: CGFloat?
        view.onUpdate = { [weak view] _ in moved = view?.rowViewport(in: "")?.offset }
        view.scrollRows(in: "rows", to: 173, animated: false)
        XCTAssertEqual(moved, 173)
        let first = try XCTUnwrap(view.visibleRows(within: "rows").first)
        XCTAssertEqual(first.key, .string("r4"))
        XCTAssertEqual(first.rect.minY, -13, accuracy: 0.01)
        let held = try XCTUnwrap(view.rowPosition(in: "rows"))
        XCTAssertEqual(held, .init(key: first.key, offset: first.rect.minY))
        try page.replaceRows("sections.rest", after: nil, removing: [], inserting: [row(-1)])
        view.updateRows(in: "rows", holding: held, keepingOffset: false, animated: false)
        XCTAssertEqual(view.rowViewport(in: "rows")?.offset, 213)
        try page.replaceRows("sections.rest", after: "r19", removing: [], inserting: [row(20)])
        view.updateRows(in: "rows", holding: nil, keepingOffset: true, animated: false)
        XCTAssertEqual(view.visibleRows(within: "rows").first?.rect, first.rect)
        XCTAssertEqual(view.renderedRow(at: CGPoint(x: 10, y: 4), within: "rows")?.key, first.key)
        view.scrollRows(in: "rows", to: 0, animated: false)
        try page.replaceRows("sections.rest", after: nil, removing: [], inserting: [row(-2)])
        view.updateRows(in: "rows", holding: nil, keepingOffset: true, animated: false)
        XCTAssertEqual(view.visibleRows(within: "rows").first?.key, .string("r-2"))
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
        let context = self.context(.light, "protected")
        let app = LoomApplicationPage(id: "protected", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 120), trust: .app)
        XCTAssertTrue(app.platformView is LoomView)
        app.page?.close()
        var mounted: LoomMacPageView?
        let destination = Destination { page, _, values, _ in
            let host = LoomMacPageView(page: page, document: document, context: context, values: values,
                                       frame: CGRect(x: 0, y: 0, width: 260, height: 120), images: nil)
            try page.attach(host.session)
            mounted = host
        }
        let page = try LoomApp.open(document: "protected", in: destination, values: [:], environment: .init(), events: self)
        defer { page.close() }
        let host = try XCTUnwrap(mounted)
        host.apply(.init(), context: nil)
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
        let rect = CGRect(x: 0, y: 0, width: 180, height: 50)
        func pixels(start: NSColorSpace) throws -> Data {
            let window = NSWindow(contentRect: rect, styleMask: .borderless, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.colorSpace = start
            let app = LoomApplicationPage(id: "colour", document: document, context: context(.light, "colour"), initialState: [:], frame: rect, trust: .app)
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
        var context = self.context(.light, "pattern")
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
    func testStyledLabelMatchesTheOriginalPageInBothThemes() throws {
        let doc = try LoomCompiler.compile("""
            VStack {
                Text("Title").fontWeight(.semibold).textAlign(.center).frame(width: 210, height: 32)
                Text("Two lines of text in a narrow frame").lineLimit(2).frame(width: 140)
                Text("A **marked** word").markdown().selectable()
            }
            """)
        try assertBothPagesDrawAlike("labels", doc, CGRect(x: 0, y: 0, width: 240, height: 140))
    }

    @available(macOS 14.0, *)
    func testDirectPageUsesTheStyledLettersOfMarkdownAndSpans() throws {
        let document = try LoomCompiler.compile("""
            VStack {
                Text("**Open** [the guide](guide)").markdown()
                Text(spans: [["text": "Prefix "], ["text": "Link", "link": "target"]])
            }
            """)
        var pictures: [Data] = []
        for choice in ["off", "links"] {
            let app = LoomApplicationPage(id: "links", document: document, context: context(.light, choice), initialState: [:], frame: CGRect(x: 0, y: 0, width: 240, height: 100), trust: .app)
            let host = try XCTUnwrap(app.platformView)
            defer { app.page?.close() }
            app.startSources()
            host.updateNow()
            app.view?.rustPage?.prepareSnapshot()
            let image = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: try XCTUnwrap(host.layer), native: (2, LoomRasterSpace.sRGB))))
            var inks: [Int] = []
            for lines in [0..<(image.pixelsHigh / 2), (image.pixelsHigh / 2)..<image.pixelsHigh] {
                let colors = lines.flatMap { y in (0..<image.pixelsWide).compactMap { image.colorAt(x: $0, y: y) } }
                inks += [colors.filter { $0.brightnessComponent < 0.3 }.count, colors.filter { $0.blueComponent - $0.redComponent > 0.5 }.count]
            }
            for ink in inks { XCTAssertGreaterThan(ink, 10, "\(choice) \(inks)") }
            if choice != "off" { XCTAssertEqual(host.accessibilityChildren()?.compactMap { ($0 as? LoomAccessibilityElement)?.accessibilityLabel() }.filter { $0.contains(" ") }.sorted(), ["Open the guide", "Prefix Link"]) }
            pictures.append(try XCTUnwrap(image.tiffRepresentation))
        }
        XCTAssertEqual(pictures[0], pictures[1])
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
        let app = LoomApplicationPage(id: "options", document: document, context: context(.light, "options"), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 300, height: 220), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = self.window(host.frame, host)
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
        let app = LoomApplicationPage(id: "edit", document: document, context: context(.light, "edit"), initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 80), trust: .app)
        let field = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = self.window(field.frame, field)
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
    func testResigningTheDirectPageEmptiesThePickerFieldAndTheTextCaret() throws {
        let document = try LoomCompiler.compile("""
            state time = ["hours": 9, "minutes": 5, "seconds": nil]
            state name = ""
            VStack {
                TimePicker(time: time).frame(width: 120, height: 30).id("t")
                TextField("Name", text: $name).id("name").frame(width: 200, height: 40)
            }
            """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "blur"
        let app = LoomApplicationPage(id: "blur", document: document, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 120), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { app.page?.close(); window.close() }
        app.startSources()
        let accent = LoomTheme.light.color(nil, default: "accent")
        func fills() -> Int {
            host.layoutSubtreeIfNeeded()
            var layers = [host.layer].compactMap { $0 }, count = 0
            while let layer = layers.popLast() {
                if layer.backgroundColor == accent { count += 1 }
                layers += layer.sublayers ?? []
            }
            return count
        }
        XCTAssertTrue(window.makeFirstResponder(host))
        host.layoutSubtreeIfNeeded()
        XCTAssertTrue(host.send([.int(16), .string("t"), .int(0)]))
        XCTAssertTrue(host.isEditable)
        XCTAssertEqual(fills(), 1)
        XCTAssertTrue(window.makeFirstResponder(nil))
        XCTAssertFalse(host.isEditable)
        XCTAssertEqual(fills(), 0)
        XCTAssertTrue(window.makeFirstResponder(host))
        XCTAssertFalse(host.isEditable)
        XCTAssertEqual(fills(), 0)
        let current = NSRange(location: NSNotFound, length: 0)
        XCTAssertTrue(host.focusField(id: "name", selectAll: false))
        host.insertText("ab", replacementRange: current)
        XCTAssertTrue(window.makeFirstResponder(nil))
        XCTAssertFalse(host.isEditable)
        XCTAssertEqual(app.value(of: "name"), .string("ab"))
        XCTAssertTrue(host.focusField(id: "name", selectAll: false))
        XCTAssertTrue(window.firstResponder === host)
        host.insertText("c", replacementRange: current)
        XCTAssertEqual(app.value(of: "name"), .string("abc"))
    }

    @available(macOS 14.0, *)
    private func showFields(_ source: String, _ body: (LoomApplicationPage, LoomMacPageView, NSWindow, () -> [HostField]) throws -> Void) throws {
        var made: [HostField] = []
        var context = LoomUIContext(theme: .light, localize: { $0 }, nativeControls: [.textField], makeNativeControl: { _, changed in
            made.append(HostField(changed))
            return made.last
        })
        context.measureNativeControl = { _, width in CGSize(width: width, height: 40) }
        context.platform.directPage = "rich"
        let app = LoomApplicationPage(id: "rich", document: try LoomCompiler.compile(source), context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 260, height: 160), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { app.page?.close(); window.close() }
        app.startSources()
        host.layoutSubtreeIfNeeded()
        try body(app, host, window) { made }
    }

    @available(macOS 14.0, *)
    func testMacPageHostsTheFieldsOfARichPage() throws {
        try showFields("""
            state note = "one"
            state sent = ""
            VStack {
                Text("Label" + focusedField)
                TextField("Note", text: $note).rich(["entities": []]).id("note").frame(width: 200, height: 40).onTap { sent = note }
            }
            """) { app, host, window, made in
            let control = try XCTUnwrap(made().first)
            XCTAssertTrue(control.field.superview === host)
            XCTAssertEqual(control.field.string, "one")
            XCTAssertEqual(control.field.frame.width, 200)
            func labels(_ layer: CALayer) -> [String] {
                layer === control.field.layer ? [] : ((layer as? CATextLayer)?.string as? String).map { [$0] } ?? [] + (layer.sublayers ?? []).flatMap(labels)
            }
            XCTAssertEqual(labels(try XCTUnwrap(host.layer)).filter { !$0.isEmpty }, ["Label"])

            control.changed(.record(["text": .string("two"), "entities": .list([])]))
            host.layoutSubtreeIfNeeded()
            XCTAssertEqual(app.value(of: "note"), .string("two"))
            XCTAssertEqual(control.field.string, "two")
            control.onSubmit?("two")
            XCTAssertEqual(app.value(of: "sent"), .string("two"))

            XCTAssertTrue(app.platformView.hasTextInput)
            XCTAssertTrue(app.platformView.firstTextInputResponder() === control.field)
            XCTAssertTrue(app.platformView.focusField(id: "note", selectAll: false))
            XCTAssertEqual(app.platformView.focusedFieldId, "note")
            XCTAssertEqual(app.value(of: "$focusedField"), .string("note"))
            XCTAssertTrue(window.makeFirstResponder(host))
            XCTAssertNil(app.platformView.focusedFieldId)
            XCTAssertEqual(app.value(of: "$focusedField"), .string(""))
            XCTAssertEqual(made().count, 1)
        }
    }

    @available(macOS 14.0, *)
    func testMacPageMovesAHostFieldWithItsScrollView() throws {
        try showFields("""
            state note = ""
            VStack {
                Rect().frame(width: 200, height: 30)
                ScrollView {
                    VStack(spacing: 0) {
                        Rect().frame(width: 200, height: 20)
                        TextField("Note", text: $note).rich(["entities": []]).id("note").frame(width: 200, height: 100)
                        Rect().frame(width: 200, height: 200)
                    }
                }.frame(width: 200, height: 40)
            }
            """) { app, host, _, made in
            let control = try XCTUnwrap(made().first), updates = control.updates
            func place() throws -> CGRect {
                let place = try XCTUnwrap(app.platformView.pageRect(id: "note"))
                XCTAssertEqual(control.field.frame.minX, place.minX, accuracy: 1)
                XCTAssertEqual(control.field.frame.minY, place.minY, accuracy: 1)
                XCTAssertNotNil(control.field.layer?.mask)
                return place
            }
            let start = try place()
            XCTAssertTrue(host.reveal(id: "note", animated: false, flash: false))
            host.layoutSubtreeIfNeeded()
            XCTAssertLessThan(try place().minY, start.minY)
            XCTAssertEqual(control.updates, updates)
        }
    }

    @available(macOS 14.0, *)
    func testMacPageHandsTheKeyboardBetweenItsOwnAndHostFields() throws {
        try showFields("""
            state query = ""
            state note = ""
            state pasted = ""
            on paste(id, text) { pasted = id + text }
            VStack {
                Text(focusedField)
                SearchField("Search", text: $query).id("search").frame(width: 200, height: 30)
                VStack { TextField("Note", text: $note).rich(["entities": []]).id("note").frame(width: 200, height: 40) }.id("card")
            }
            """) { app, host, window, made in
            let control = try XCTUnwrap(made().first), end = NSRange(location: NSNotFound, length: 0)
            func check(_ id: String, _ text: String) {
                host.layoutSubtreeIfNeeded()
                XCTAssertEqual(host.focusedFieldId, id)
                XCTAssertEqual(app.value(of: "$focusedField"), .string(id))
                XCTAssertEqual(host.isEditable, id == "search")
                XCTAssertTrue(host.paste(text))
                XCTAssertEqual(app.value(of: "pasted"), .string(id + text))
            }
            XCTAssertTrue(host.focusField(id: "search", selectAll: false))
            check("search", "a")
            XCTAssertTrue(window.makeFirstResponder(control.field))
            check("note", "g")
            for _ in 0..<5 { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1)); host.layoutSubtreeIfNeeded() }
            check("note", "h")
            XCTAssertTrue(host.focusField(id: "search", selectAll: false))
            host.insertText("one", replacementRange: end)
            host.doCommand(by: #selector(NSResponder.insertTab(_:)))
            XCTAssertTrue(control.field === window.firstResponder)
            check("note", "b")
            XCTAssertTrue(host.focusField(id: "search", selectAll: false))
            XCTAssertTrue(host.focusField(id: "card", selectAll: false))
            check("note", "d")
            XCTAssertTrue(host.focusField(id: "search", selectAll: false))
            check("search", "e")
            XCTAssertTrue(window.makeFirstResponder(control.field))
            check("note", "f")
            host.shake(id: "card", silent: true)
            XCTAssertEqual(control.shakes, 1)
            XCTAssertTrue(host.focusField(id: "search", selectAll: false))
            check("search", "c")
            host.insertText("s", replacementRange: end)
            XCTAssertEqual(app.value(of: "query"), .string("ones"))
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
        var host: LoomMacPageView?
        let destination = LoomView.destination(id: "edit", document: doc, context: context(.light, "edit"),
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

    @available(macOS 14.0, *)
    func testPathTextMatchesTheOriginalPageInBothThemesAndAnimatesOnCoreAnimation() throws {
        let still = try LoomCompiler.compile("""
            ZStack(alignment: .topLeading) {
                Text("UQAR EBVW · 0421")
                    .font(size: 13, weight: "semibold")
                    .monospaced()
                    .color(.accent)
                    .lineLimit(1)
                    .frame(width: 240, height: 180)
                    .alongPath(rect: [16, 12, 208, 156], radius: 28, offset: 36, anchor: "center", repeat: 2, tracking: 2, inset: 4, speed: 0)
            }.frame(width: 240, height: 180)
            """)
        let rect = CGRect(x: 0, y: 0, width: 240, height: 180)
        try assertBothPagesDrawAlike("path-text", still, rect)
        let moving = try LoomCompiler.compile("""
            state tint = "#0052b3"
            ZStack(alignment: .topLeading) {
                Text("UQAR EBVW").font(size: 13).color(tint).frame(width: 240, height: 180)
                    .alongPath(rect: [16, 12, 208, 156], radius: 28, speed: 18)
            }.frame(width: 240, height: 180)
            """)
        let context = LoomUIContext(theme: .light, localize: { $0 })
        let app = LoomApplicationPage(id: "path-moving", document: moving, context: context, initialState: [:], frame: rect, trust: .app)
        defer { app.page?.close() }
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        app.startSources()
        host.updateNow()
        func animatedLetters(in root: CALayer) -> [CALayer] {
            var stack = [root], found = [CALayer]()
            while let layer = stack.popLast() {
                if layer.animation(forKey: TextPathLetters.animationKey) != nil { found.append(layer) }
                stack += layer.sublayers ?? []
            }
            return found
        }
        let root = try XCTUnwrap(host.layer)
        let first = animatedLetters(in: root)
        XCTAssertGreaterThan(first.count, 4)
        for layer in first {
            let move = try XCTUnwrap(layer.animation(forKey: TextPathLetters.animationKey) as? CAKeyframeAnimation)
            XCTAssertEqual(move.repeatCount, .infinity)
            XCTAssertNotNil(layer.animation(forKey: LoomTextPathLayout.rotationAnimationKey))
        }
        try app.page?.update(.init(reducedMotion: true))
        host.updateNow()
        XCTAssertTrue(animatedLetters(in: root).isEmpty)
        XCTAssertTrue(failures.isEmpty)
    }

    @available(macOS 14.0, *)
    func testAudioDocumentMatchesTheOriginalPageInBothThemes() throws {
        let document = try LoomCompiler.compile("""
            import audio
            on chime() { audio.play("builtin:coin") }
            VStack(spacing: 12) {
                Text("Craft").font(size: 18, weight: "semibold").color(.text)
                Rect().fill(.accent).cornerRadius(12).frame(width: 140, height: 48)
                    .sound("builtin:engine", loop: true, volume: 0)
            }.frame(width: 240, height: 180).background(.background).audio(rolloff: 0, range: 240)
            """)
        try assertBothPagesDrawAlike("audio-visual", document, CGRect(x: 0, y: 0, width: 240, height: 180))
        XCTAssertTrue(failures.isEmpty)
    }

    @available(macOS 14.0, *)
    func testShadersMatchTheOriginalPageInBothThemesAndKeepUntrustedLimits() throws {
        let document = try LoomCompiler.compile("""
            VStack(spacing: 10) {
                MetalView("aurora", "#3388ff", "#ff44aa", still: true).frame(width: 180, height: 44)
                HStack(spacing: 12) {
                    ZStack { Rect().fill(.accent).cornerRadius(8).frame(width: 72, height: 36) }
                        .frame(width: 72, height: 36)
                        .layerEffect("identity", passes: [["blur": 3]])
                    ZStack { Rect().fill("#e5484d").cornerRadius(8).frame(width: 72, height: 36) }
                        .frame(width: 72, height: 36)
                        .colorEffect("grayscale", 1)
                }
            }.frame(width: 240, height: 180).background(.background)
            """)
        let rect = CGRect(x: 0, y: 0, width: 240, height: 180)
        func settle() {
            LoomSoftwarePasses.queue.sync {}
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
            LoomSoftwarePasses.queue.sync {}
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
        }
        try assertBothPagesDrawAlike("shader-visual", document, rect) { app in
            app.platformView.updateNow()
            app.view?.waitForBackgroundWork()
            app.view?.rustPage?.prepareSnapshot()
            settle()
            let layer = try XCTUnwrap(app.platformView.layer)
            let frames = LoomShaders.snapshotFrames(under: [layer])
            defer { LoomLayerTransaction.still { frames.forEach { $0.removeFromSuperlayer() } } }
            let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
            return [try XCTUnwrap(image.dataProvider?.data as Data?)]
        }
        let untrustedDoc = try LoomCompiler.compile("""
            VStack(spacing: 8) {
                MetalView("aurora", "#3388ff", "#ff44aa", still: true).frame(width: 80, height: 40)
                ZStack { Rect().fill("#e5484d").frame(width: 60, height: 24) }.colorEffect("grayscale", 1)
            }.frame(width: 120, height: 90)
            """, trust: .untrusted)
        let context = LoomUIContext(theme: .light, localize: { $0 })
        var mounted: LoomMacPageView?
        let destination = Destination { page, _, values, _ in
            let host = LoomMacPageView(page: page, document: untrustedDoc, context: context, values: values,
                                       frame: CGRect(x: 0, y: 0, width: 120, height: 90), images: nil, trust: .untrusted)
            try page.attach(host.session)
            mounted = host
        }
        let page = try LoomApp.open(document: "untrusted-shader", in: destination, values: [:], environment: .init(), events: self)
        defer { page.close() }
        let host = try XCTUnwrap(mounted)
        host.apply(.init(), context: nil)
        host.updateNow()
        var states = [LoomShaderState]()
        var stack = [try XCTUnwrap(host.layer)]
        while let current = stack.popLast() {
            if let shader = (current as? LoomLayer)?.shader { states.append(shader) }
            stack += current.sublayers ?? []
        }
        XCTAssertEqual(states.count, 2)
        for state in states {
            XCTAssertEqual(state.budget, 0.002)
            XCTAssertNil(state.textureContext)
        }
        page.close()
        for state in states { XCTAssertNil(state.owner?.shader) }
        let elementDoc = try LoomCompiler.compile("""
            HStack(spacing: 8) {
                Rect().fill("#22aa44").frame(width: 24, height: 24).id("swatch")
                MetalView("aurora", "#3388ff", "#ff44aa", still: true, textures: [["element": "swatch"]]).frame(width: 40, height: 24)
                ZStack { Rect().fill("#0000ff").frame(width: 24, height: 24) }.shader("no_such_shader")
            }.frame(width: 140, height: 40)
            """, trust: .app)
        let elementApp = LoomApplicationPage(id: "shader-element", document: elementDoc, context: context, initialState: [:],
                                             frame: CGRect(x: 0, y: 0, width: 140, height: 40), trust: .app)
        defer { elementApp.page?.close() }
        let elementHost = try XCTUnwrap(elementApp.platformView as? LoomMacPageView)
        elementApp.startSources()
        elementHost.updateNow()
        let deadline = Date().addingTimeInterval(2)
        var bound: LoomShaderState?
        while bound?.inputs?.binding(0) == nil, Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            var walk = [try XCTUnwrap(elementHost.layer)]
            while let current = walk.popLast() {
                if let shader = (current as? LoomLayer)?.shader, shader.inputs != nil { bound = shader; break }
                walk += current.sublayers ?? []
            }
        }
        XCTAssertNotNil(bound?.inputs?.binding(0))
        XCTAssertTrue(failures.isEmpty)
    }
}

private final class HostField: LoomNativeTextInput {
    let field = NSTextView()
    let changed: (LoomApp.Value) -> Void
    var onSubmit: ((String) -> Void)?
    var view: NSView { field }
    var responder: NSResponder? { field }

    private(set) var updates = 0

    init(_ changed: @escaping (LoomApp.Value) -> Void) { self.changed = changed }

    func update(_ element: Element, theme: LoomTheme, animated: Bool) { (field.string, updates) = (element.style.text, updates + 1) }
    private(set) var shakes = 0
    func shake() { shakes += 1 }
}
