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
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "peer"
        let images = FakeImageSource()
        images.synchronous = false
        let app = LoomApplicationPage(id: "peer", document: document, context: context, initialState: [:],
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
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "scroll"
        let app = LoomApplicationPage(id: "scroll", document: doc, context: context, initialState: [:],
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
                XCTAssertEqual(layer.frame.width, LoomScrollIndicator.width(expanded: false, style: LoomScrollIndicator.style))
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
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.platform.directPage = direct ? "photos" : "other"
            let first = FakeImageSource(), next = FakeImageSource()
            first.synchronous = false
            let app = LoomApplicationPage(id: "photos", document: doc, context: context, initialState: [:],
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
    func testPageMountUsesTheWholeCompiledDocumentRegardlessOfItsName() throws {
        let plain = try LoomCompiler.compile(#"VStack { Text("Hello") Button("Done") {} }"#)
        let frame = CGRect(x: 0, y: 0, width: 260, height: 120)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = nil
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
        for theme in [LoomTheme.light, .dark] {
            var images: [Data] = []
            for original in [true, false] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = original ? "off" : nil
                let app = LoomApplicationPage(id: "glass", document: document, context: context, initialState: [:], frame: frame, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                app.startSources()
                app.platformView.updateNow()
                app.view?.waitForBackgroundWork()
                app.view?.rustPage?.prepareSnapshot()
                let layer = try XCTUnwrap(app.platformView.layer)
                let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
                images.append(try XCTUnwrap(image.dataProvider?.data as Data?))
            }
            XCTAssertTrue(images[0].contains { $0 != images[0][0] })
            XCTAssertEqual(images[0], images[1])
        }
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
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = nil
        let app = LoomApplicationPage(id: "list", document: document, context: context, initialState: [:],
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
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "protected"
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
    func testStyledLabelMatchesTheOriginalPageInBothThemes() throws {
        let doc = try LoomCompiler.compile("""
            VStack {
                Text("Title").fontWeight(.semibold).textAlign(.center).frame(width: 210, height: 32)
                Text("Two lines of text in a narrow frame").lineLimit(2).frame(width: 140)
                Text("A **marked** word").markdown().selectable()
            }
            """)
        let rect = CGRect(x: 0, y: 0, width: 240, height: 140)
        for theme in [LoomTheme.light, .dark] {
            var pictures = [Data]()
            for original in [true, false] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = original ? "off" : nil
                let app = LoomApplicationPage(id: "labels", document: doc, context: context, initialState: [:], frame: rect, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                app.startSources()
                app.platformView.updateNow()
                app.view?.waitForBackgroundWork()
                app.view?.rustPage?.prepareSnapshot()
                let layer = try XCTUnwrap(app.platformView.layer)
                let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
                pictures.append(try XCTUnwrap(image.dataProvider?.data as Data?))
            }
            XCTAssertTrue(pictures[0].contains { $0 != pictures[0][0] })
            XCTAssertEqual(pictures[0], pictures[1])
        }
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
        for theme in [LoomTheme.light, .dark] {
            var pictures = [Data]()
            for original in [true, false] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = original ? "off" : nil
                let app = LoomApplicationPage(id: "path-text", document: still, context: context, initialState: [:], frame: rect, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                XCTAssertEqual(app.platformView is LoomMacPageView, !original)
                app.startSources()
                app.platformView.updateNow()
                app.view?.waitForBackgroundWork()
                app.view?.rustPage?.prepareSnapshot()
                let layer = try XCTUnwrap(app.platformView.layer)
                let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
                pictures.append(try XCTUnwrap(image.dataProvider?.data as Data?))
            }
            XCTAssertEqual(pictures[0].count, pictures[1].count)
            XCTAssertTrue(pictures[0].contains { $0 != pictures[0][0] })
            let maxDiff = zip(pictures[0], pictures[1]).reduce(0) { max($0, abs(Int($1.0) - Int($1.1))) }
            XCTAssertEqual(maxDiff, 0)
        }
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
        let rect = CGRect(x: 0, y: 0, width: 240, height: 180)
        for theme in [LoomTheme.light, .dark] {
            var pictures = [Data]()
            for original in [true, false] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = original ? "off" : nil
                let app = LoomApplicationPage(id: "audio-visual", document: document, context: context, initialState: [:], frame: rect, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                XCTAssertEqual(app.platformView is LoomMacPageView, !original)
                app.startSources()
                app.platformView.updateNow()
                app.view?.waitForBackgroundWork()
                app.view?.rustPage?.prepareSnapshot()
                let layer = try XCTUnwrap(app.platformView.layer)
                let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
                pictures.append(try XCTUnwrap(image.dataProvider?.data as Data?))
            }
            XCTAssertEqual(pictures[0].count, pictures[1].count)
            XCTAssertTrue(pictures[0].contains { $0 != pictures[0][0] })
            let maxDiff = zip(pictures[0], pictures[1]).reduce(0) { max($0, abs(Int($1.0) - Int($1.1))) }
            XCTAssertEqual(maxDiff, 0)
        }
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
        for theme in [LoomTheme.light, .dark] {
            var pictures = [Data]()
            for original in [true, false] {
                var context = LoomUIContext(theme: theme, localize: { $0 })
                context.platform.directPage = original ? "off" : nil
                let app = LoomApplicationPage(id: "shader-visual", document: document, context: context, initialState: [:], frame: rect, trust: .app)
                defer { app.page?.close() }
                XCTAssertEqual(app.view != nil, original)
                XCTAssertEqual(app.platformView is LoomMacPageView, !original)
                app.startSources()
                app.platformView.updateNow()
                app.view?.waitForBackgroundWork()
                app.view?.rustPage?.prepareSnapshot()
                settle()
                let layer = try XCTUnwrap(app.platformView.layer)
                let frames = LoomShaders.snapshotFrames(under: [layer])
                defer { LoomLayerTransaction.still { frames.forEach { $0.removeFromSuperlayer() } } }
                let image = try XCTUnwrap(LoomLayerSnapshot.image(of: layer, native: (2, LoomRasterSpace.sRGB)))
                pictures.append(try XCTUnwrap(image.dataProvider?.data as Data?))
            }
            XCTAssertEqual(pictures[0].count, pictures[1].count)
            XCTAssertTrue(pictures[0].contains { $0 != pictures[0][0] })
            let maxDiff = zip(pictures[0], pictures[1]).reduce(0) { max($0, abs(Int($1.0) - Int($1.1))) }
            XCTAssertEqual(maxDiff, 0)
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
