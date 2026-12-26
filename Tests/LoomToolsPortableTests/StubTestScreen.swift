import Foundation
@_spi(LoomTools) import LoomCore
@_spi(LoomDesktop) @testable import LoomTools

private final class StubMeasurer: TextMeasurer {
    func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: 40, height: 20) }
    func imageSize(_ element: Element) -> CGSize { .zero }
}

class StubTestScreen: LoomTestScreen {
    let test: LoomTestState
    let session: LoomLayoutSession
    var runtime: LoomRuntime { session.runtime }
    var updates = 0

    init(_ document: Document, scenario: LoomScenario, diagnostics: LoomDiagnostics? = nil, profiler: LoomProfiler? = nil) throws {
        test = try LoomTestState(scenario, for: document, registry: .standard, recordCalls: false)
        if let diagnostics {
            session = diagnostics.withRecording {
                LoomLayoutSession(document: document, measurer: StubMeasurer(), libraries: .standard, trust: .app)
            }
        } else {
            session = LoomLayoutSession(document: document, measurer: StubMeasurer(), libraries: .standard, trust: .app)
        }
        session.runtime.profiler = profiler
        update()
    }

    func update() {
        updates += 1
        _ = session.layout(in: CGSize(width: 240, height: 120))
    }

    func settle() { update() }
    func pinShift(_ element: Element) -> CGFloat { 0 }
    func isVisible(_ element: Element) -> Bool { true }
    func hiddenReason(_ element: Element) -> String? { nil }
    func tapProblem(_ element: Element) -> String? { nil }
    func tap(_ element: Element, at local: CGPoint?) -> Bool { false }
    func enter(_ text: String, into element: Element) -> Bool { false }
    func openMenu(of element: Element, at local: CGPoint?) -> Bool { false }
    func focus(on element: Element) {}
    func press(_ key: String) -> Bool { false }
    func select(_ index: Int, in element: Element) -> Bool { false }
    func move(_ element: Element, to index: Int) -> String? { nil }

    func scroll(_ element: Element, by distance: Double) {
        if element.kind == .hscroll {
            let upper = max(0, element.contentSize.width - element.frame.width)
            element.scrollOffset.x = max(0, min(upper, element.scrollOffset.x + distance))
        } else {
            element.scrollOffset.y = max(0, min(element.maxScrollOffset, element.scrollOffset.y + distance))
        }
    }
}
