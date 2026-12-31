import LoomCompiler
import LoomCore
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class WindowPlaceTests: DocumentsCase {
    private var asked: [Bool?] = []

    override func setUp() {
        hold(Desktop.turnFullScreen, { [weak self] in self?.asked.append($0) }) { Desktop.turnFullScreen = $0 }
    }

    override func tearDown() {
        (Desktop.main.place, Desktop.main.placeChanged) = (nil, nil)
    }

    private func show(trust: LoomTrust) throws {
        size = CGSize(width: 300, height: 200)
        let document = try LoomCompiler.compile(#"""
        VStack {
            Button("Toggle") { emit("fullScreen") }.id("toggle")
            Button("On") { emit("fullScreen", true) }.id("on")
            Button("Off") { emit("fullScreen", false) }.id("off")
            Button("Wrong") { emit("fullScreen", "yes") }.id("wrong")
        }
        """#)
        Desktop.screen = try Desktop.start(with: Screen(document: document, title: "Film", size: size, state: [:], trust: trust))
        draw()
    }

    func testADocumentTurnsFullScreen() throws {
        try show(trust: .app)
        try ["toggle", "on", "off", "wrong"].forEach(tap)
        XCTAssertEqual(asked, [nil, true, false])
    }

    func testAUserDocumentCannotTurnFullScreen() throws {
        try show(trust: .user)
        try ["toggle", "on"].forEach(tap)
        XCTAssertEqual(asked, [])
    }

    func testAWindowThatIsNotOpenLeavesTheOthersAlone() {
        HostWindow(id: 77).setFullScreen(true)
        XCTAssertEqual(asked, [])
        Desktop.main.setFullScreen(true)
        XCTAssertEqual(asked, [true])
    }

    func testAPlaceSurvivesTheHostAndAFile() throws {
        let file = folder.appendingPathComponent("window.json")
        XCTAssertNil(WindowPlace(contentsOf: file))
        for state in WindowPlace.State.allCases {
            let place = WindowPlace(frame: CGRect(x: -20, y: 30.5, width: 640, height: 480), state: state)
            XCTAssertEqual(WindowPlace(place.hosted), place)
            let finish = Desktop.main.keepPlace { try $0.write(to: file) }
            Desktop.main.moved(to: place)
            finish()
            XCTAssertEqual(WindowPlace(contentsOf: file), place)
        }
        try Data("{".utf8).write(to: file)
        XCTAssertNil(WindowPlace(contentsOf: file))
    }

    func testMovesShareOneWriteAndTheLastPlaceWins() {
        let started = DispatchSemaphore(value: 0), release = DispatchSemaphore(value: 0)
        var saved: [WindowPlace] = []
        let finish = Desktop.main.keepPlace { place in
            if place == self.full {
                XCTAssertFalse(Thread.isMainThread)
                started.signal()
                XCTAssertEqual(release.wait(timeout: .now() + 3), .success)
            }
            saved.append(place)
        }
        Desktop.main.moved(to: small)
        Thread.sleep(forTimeInterval: 0.15)
        let earliest = DispatchTime.now() + 0.25
        Desktop.main.moved(to: full)
        XCTAssertEqual(started.wait(timeout: .now() + 3), .success)
        XCTAssertGreaterThanOrEqual(DispatchTime.now(), earliest)
        Desktop.main.moved(to: small)
        DispatchQueue.global().asyncAfter(deadline: .now() + 0.05) { release.signal() }
        finish()
        XCTAssertEqual(saved, [full, small])
    }

    func testSessionEndSavesBeforeTheLoopReturnsAndStopsPendingWrites() throws {
        let file = folder.appendingPathComponent("window.json")
        let running = Desktop.running
        defer { Desktop.running = running }
        Desktop.running = { [self] _ in
            Desktop.main.moved(to: full)
            HostWindow(id: 77).moved(to: small)
            NotificationCenter.default.post(name: Desktop.willTerminate, object: nil)
            XCTAssertEqual(WindowPlace(contentsOf: file), full)
            Desktop.main.moved(to: small)
            return true
        }
        try show(trust: .app)
        XCTAssertTrue(try Desktop.run(XCTUnwrap(Desktop.screen), LoomDesktop.Options(["--place", file.path])))
        XCTAssertEqual(WindowPlace(contentsOf: file), full)
        Desktop.running = { [self] _ in
            Desktop.main.moved(to: small)
            return true
        }
        XCTAssertTrue(try Desktop.run(XCTUnwrap(Desktop.screen), LoomDesktop.Options(["--place", file.path, "--size", "640x480"])))
        XCTAssertEqual(WindowPlace(contentsOf: file), full)
        try small.write(to: file)
        Thread.sleep(forTimeInterval: 0.5)
        XCTAssertEqual(WindowPlace(contentsOf: file), small)
    }

    func testAnUnwritablePlaceWarnsOnlyOnce() {
        let failed = expectation(description: "write failed")
        let file = folder.appendingPathComponent("absent/window.json")
        let finish = Desktop.main.keepPlace { place in
            defer { if place == self.small { failed.fulfill() } }
            try place.write(to: file)
        }
        Desktop.main.moved(to: small)
        wait(for: [failed], timeout: 3)
        Desktop.main.moved(to: full)
        finish()
        XCTAssertEqual(notes.filter { $0.contains("cannot keep the place") }.count, 1)
    }

    private let small = WindowPlace(frame: CGRect(x: 1, y: 2, width: 300, height: 200))
    private var full: WindowPlace { WindowPlace(frame: small.frame, state: .fullScreen) }

    func testAWindowTellsOnlyNewPlaces() {
        var told: [WindowPlace] = []
        Desktop.main.placeChanged = { told.append($0) }
        for place in [small, small, full, small] { Desktop.main.moved(to: place) }
        XCTAssertEqual(told, [small, full, small])
        XCTAssertEqual(Desktop.main.place, small)
    }
}
