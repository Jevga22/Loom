import XCTest
@testable import LoomUI

final class CaptureTreeTests: XCTestCase {
    private final class Layer: LoomCaptureLayer {
        let name: String
        weak var superlayer: Layer?
        var mask: Layer?
        var sublayers: [Layer]?
        var isHidden = false
        var bounds = CGRect(x: 0, y: 0, width: 10, height: 10)
        var masksToBounds = false
        var x: CGFloat = 0

        init(_ name: String, _ children: Layer...) {
            self.name = name
            for child in children { addSublayer(child) }
        }

        func addSublayer(_ layer: Layer) {
            layer.superlayer = self
            if sublayers == nil { sublayers = [] }
            sublayers?.append(layer)
        }

        func convert(_ rect: CGRect, from layer: Layer?) -> CGRect {
            XCTAssertTrue(layer === superlayer)
            return rect.offsetBy(dx: -x, dy: 0)
        }
    }

    private final class Renderer: LoomCaptureRenderer {
        var events: [String] = []
        var layer: Layer? { didSet { events.append(layer?.name ?? "detach") } }
        var bounds: CGRect = .zero { didSet { events.append("bounds") } }

        func commitCaptureTransaction() {
            XCTAssertEqual(layer?.bounds, bounds)
            events.append("commit")
        }

        func flushCaptureTransaction() { events.append("flush") }
        func beginCaptureFrame() { events.append("begin") }
        func addUpdate(_ rect: CGRect) {
            XCTAssertEqual(rect, bounds)
            events.append("update")
        }
        func render() { events.append("render") }
        func endFrame() { events.append("end") }
    }

    func testRenderingAnAttachedFrameLeavesItsTransactionAndCanvasAlone() {
        let renderer = Renderer()
        let canvas = Layer("source")
        renderer.layer = canvas
        renderer.bounds = CGRect(x: 2, y: 1, width: 7, height: 12)
        renderer.events = []
        renderer.renderCaptureFrame()
        XCTAssertTrue(renderer.layer === canvas)
        XCTAssertEqual(renderer.events, ["begin", "update", "render", "end"])
    }

    func testCaptureUpdatesTheWholeCanvasAndOnlyFlushesAfterDetachForShaders() {
        let renderer = Renderer()
        let shader = Layer("shader")
        shader.bounds = CGRect(x: 2, y: -3, width: 14, height: 8)
        renderer.submitCapture(shader, flushAfterDetach: true)
        XCTAssertNil(renderer.layer)
        XCTAssertEqual(renderer.events, ["shader", "bounds", "commit", "flush", "begin", "update", "render", "end", "detach", "flush"])

        renderer.events = []
        renderer.submitCapture(Layer("headless"), flushAfterDetach: false)
        XCTAssertNil(renderer.layer)
        XCTAssertEqual(renderer.events, ["headless", "bounds", "commit", "flush", "begin", "update", "render", "end", "detach"])
    }

    func testMaskHasItsOwnUnrestrictedTreeBeforeOrderedChildren() throws {
        let hidden = Layer("hidden")
        hidden.isHidden = true
        let dot = Layer("dot")
        dot.x = 500
        let root = Layer("root", Layer("a"), Layer("b"))
        root.mask = Layer("mask", hidden, Layer("unsupported", Layer("lost")), dot)
        root.mask?.isHidden = true
        let limit = LoomCaptureLimit(stop: Layer("other"), skipped: [ObjectIdentifier(dot)], clip: root.bounds)
        var reads: [String] = []
        let tree = try XCTUnwrap(LoomCaptureTree(root, limit: limit) { layer -> String? in
            reads.append(layer.name)
            return layer.name == "unsupported" ? nil : layer.name
        })
        XCTAssertEqual(reads, ["root", "mask", "unsupported", "dot", "a", "b"])
        XCTAssertEqual(limit.copied, 3)
        var restored: [String] = []
        let copy = tree.make {
            restored.append($0)
            return Layer($0)
        }
        XCTAssertEqual(restored, ["root", "mask", "dot", "a", "b"])
        XCTAssertEqual(copy.mask?.sublayers?.first?.name, "dot")
        XCTAssertEqual(copy.sublayers?.map(\.name), ["a", "b"])
    }

    func testRestoringTwiceAfterReleasingTheSourceMakesIndependentTrees() throws {
        weak var source: Layer?
        func capture() throws -> LoomCaptureTree<Layer, String> {
            let root = Layer("root", Layer("child"))
            root.mask = Layer("mask")
            source = root
            return try XCTUnwrap(LoomCaptureTree(root, limit: nil) { $0.name })
        }
        let tree = try capture()
        XCTAssertNil(source)
        let first = tree.make { Layer($0) }
        let second = tree.make { Layer($0) }
        XCTAssertFalse(first === second)
        XCTAssertFalse(first.mask === second.mask)
        let child = try XCTUnwrap(second.sublayers?.first)
        XCTAssertFalse(first.sublayers?.first === child)
        XCTAssertTrue(child.superlayer === second)
    }

    func testNestedStopPrecedesExclusionAndEndsEveryAncestor() throws {
        let stop = Layer("stop")
        stop.isHidden = true
        let branch = Layer("branch", stop, Layer("later"))
        branch.x = 500
        branch.masksToBounds = true
        let skipped = Layer("skipped")
        let root = Layer("root", skipped, branch, Layer("last"))
        let limit = LoomCaptureLimit(stop: stop, skipped: [ObjectIdentifier(skipped)], clip: root.bounds)
        var reads: [String] = []
        _ = try XCTUnwrap(LoomCaptureTree(root, limit: limit) { layer in
            reads.append(layer.name)
            return layer.name
        })
        XCTAssertEqual(reads, ["root", "branch"])
        XCTAssertTrue(limit.state.reached)
        XCTAssertEqual(limit.state.clip, root.bounds)
        XCTAssertEqual(limit.copied, 2)
    }

    func testLocalClipFollowsTheBranchAndRestoresAfterRejectedNodes() throws {
        let visible = Layer("visible")
        visible.x = -500
        let branch = Layer("branch", Layer("outside"), visible)
        branch.x = 500
        let rejected = Layer("rejected", Layer("lost"))
        rejected.x = 300
        let root = Layer("root", branch, Layer("sibling"), rejected)
        let limit = LoomCaptureLimit(stop: Layer("other"), skipped: [], clip: root.bounds)
        let tree = try XCTUnwrap(LoomCaptureTree(root, limit: limit) { layer -> String? in
            if layer === rejected { return nil }
            return layer.name
        })
        let copy = tree.make { Layer($0) }
        XCTAssertEqual(copy.sublayers?.map(\.name), ["branch", "sibling"])
        XCTAssertEqual(copy.sublayers?.first?.sublayers?.map(\.name), ["visible"])
        XCTAssertEqual(limit.copied, 4)
        XCTAssertEqual(limit.state.clip, root.bounds)
    }
}
