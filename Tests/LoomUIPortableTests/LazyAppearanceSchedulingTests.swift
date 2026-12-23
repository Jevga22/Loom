import LoomCompiler
import LoomCore
import XCTest
@testable import LoomUI

final class LazyAppearanceSchedulingTests: XCTestCase {
    private func appearanceRuntime() throws -> LoomRuntime {
        let document = try LoomCompiler.compile("""
        state shown = 0
        Text("Row").onAppear { shown = shown + 1 }
        """)
        return LoomRuntime(document: document, trust: .app)
    }

    func testCoordinatorIsCachedForItsRuntimeIncludingDisabledDocuments() throws {
        let runtime = LoomRuntime(document: try LoomCompiler.compile("Text(\"Static\")"), trust: .app)
        var cached: LoomLazyAppearanceCoordinator?
        XCTAssertNil(LoomLazyAppearanceScheduling.activeCoordinator(for: runtime, cached: &cached))
        let disabled = try XCTUnwrap(cached)
        XCTAssertNil(LoomLazyAppearanceScheduling.activeCoordinator(for: runtime, cached: &cached))
        XCTAssertTrue(cached === disabled)
        XCTAssertNil(LoomLazyAppearanceScheduling.PendingFlush(disabled))

        let replacement = try appearanceRuntime()
        let active = try XCTUnwrap(LoomLazyAppearanceScheduling.activeCoordinator(for: replacement, cached: &cached))
        XCTAssertFalse(active === disabled)
        XCTAssertTrue(LoomLazyAppearanceScheduling.activeCoordinator(for: replacement, cached: &cached) === active)
    }

    func testDeferredFlushClearsSchedulingBeforeRunningTheCallback() throws {
        let runtime = try appearanceRuntime()
        var cached: LoomLazyAppearanceCoordinator?
        let coordinator = try XCTUnwrap(LoomLazyAppearanceScheduling.activeCoordinator(for: runtime, cached: &cached))
        let work = try XCTUnwrap(LoomLazyAppearanceScheduling.PendingFlush(coordinator))
        XCTAssertNil(LoomLazyAppearanceScheduling.PendingFlush(coordinator))
        work.run {
            XCTAssertNotNil(LoomLazyAppearanceScheduling.PendingFlush(coordinator))
        }
    }

    func testReplacingTheCoordinatorKeepsQueuedWorkWithoutRetainingTheOldCoordinator() throws {
        let originalRuntime = try appearanceRuntime()
        let replacementRuntime = try appearanceRuntime()
        var cached: LoomLazyAppearanceCoordinator?
        weak var original = LoomLazyAppearanceScheduling.activeCoordinator(for: originalRuntime, cached: &cached)
        XCTAssertNotNil(original)
        var flushed = false
        let work = try XCTUnwrap(LoomLazyAppearanceScheduling.PendingFlush(original))
        let replacement = try XCTUnwrap(LoomLazyAppearanceScheduling.activeCoordinator(for: replacementRuntime, cached: &cached))
        XCTAssertNil(original)
        let replacementWork = try XCTUnwrap(LoomLazyAppearanceScheduling.PendingFlush(replacement))
        work.run { flushed = true }
        XCTAssertTrue(flushed)
        XCTAssertNil(LoomLazyAppearanceScheduling.PendingFlush(replacement))
        replacementWork.run {}
        XCTAssertNotNil(LoomLazyAppearanceScheduling.PendingFlush(replacement))
    }
}
