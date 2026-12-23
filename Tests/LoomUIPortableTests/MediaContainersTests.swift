@testable import LoomUI
import XCTest

final class MediaContainersTests: XCTestCase {
    private final class Scroll {}
    private final class Container {
        var media = 0
    }

    private let feed = Scroll(), sidebar = Scroll()

    private func id(_ scroll: Scroll) -> ObjectIdentifier { ObjectIdentifier(scroll) }

    func testAScrollKeepsItsContainer() {
        var containers = LoomMediaContainers<Container>()
        XCTAssertTrue(containers.isEmpty)
        let first = containers.open(id(feed)) { Container() }
        XCTAssertTrue(first.isNew)
        let again = containers.open(id(feed)) {
            XCTFail("the container exists")
            return Container()
        }
        XCTAssertFalse(again.isNew)
        XCTAssertTrue(again.container === first.container)
        XCTAssertTrue(containers[id(feed)] === first.container)
        XCTAssertNil(containers[id(sidebar)])
    }

    func testAContainerIsSettledOnlyAfterThisPassPlacedIt() {
        var containers = LoomMediaContainers<Container>()
        let container = containers.open(id(feed)) { Container() }.container
        XCTAssertNil(containers.settled(id(feed), in: []))
        XCTAssertTrue(containers.settled(id(feed), in: [id(feed)]) === container)
        XCTAssertNil(containers.settled(id(sidebar), in: [id(sidebar)]), "a placed scroll without a container gets a new one")
    }

    func testOnlyEmptyContainersThatWereNotPlacedAreClosed() {
        var containers = LoomMediaContainers<Container>()
        let playing = containers.open(id(feed)) { Container() }.container
        playing.media = 1
        let idle = containers.open(id(sidebar)) { Container() }.container
        XCTAssertTrue(containers.close(outside: [id(sidebar)]) { $0.media == 0 }.isEmpty)
        let closed = containers.close(outside: []) { $0.media == 0 }
        XCTAssertEqual(closed.count, 1)
        XCTAssertTrue(closed.first === idle)
        XCTAssertNil(containers[id(sidebar)])
        XCTAssertEqual(containers.values.count, 1)
        playing.media = 0
        XCTAssertEqual(containers.close(outside: []) { $0.media == 0 }.count, 1)
        XCTAssertTrue(containers.isEmpty)
    }

    func testTheOverlayGoesToTheOpenedContainerOrToTheOneThatExists() {
        var containers = LoomMediaContainers<Container>()
        XCTAssertNil(containers.overlayHost(opened: nil))
        let container = containers.open(id(feed)) { Container() }.container
        XCTAssertTrue(containers.overlayHost(opened: nil) === container)
        let opened = Container()
        XCTAssertTrue(containers.overlayHost(opened: opened) === opened)
    }
}
