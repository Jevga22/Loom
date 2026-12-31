import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDeveloperTools {
    public func tree(_ screen: URL, scenario name: String? = nil, element: String? = nil, question: String? = nil, tokens: Int? = nil, width: Double? = nil) throws -> [[String: Any]] {
        var scenario = try LoomScenarioFile.load(beside: screen).resolve(name)
        try LoomTestState.validateWidth(width)
        if let width { scenario.width = width }
        let document = try compile(screen)
        let session = try makeSession(document, scenario: scenario)
        try session.playScenario()
        var rows = session.view.agentTree(
            limit: LoomTestState.inspectLimit, details: true, element: element, question: question, tokens: tokens ?? LoomTestState.inspectTokens
        )
        rows = try LoomTestState.requireMatchedElement(rows, element: element)
        if !profile.skinImplementations.isEmpty {
            for i in rows.indices {
                for call in rows[i]["components"] as? [String] ?? [] {
                    guard let name = call.split(separator: "@").first.map(String.init), let skin = profile.skinImplementations[name] else { continue }
                    rows[i]["skin"] = "\(skin)/components/\(name).loom"
                    break
                }
            }
        }
        return rows
    }
}

extension LoomDeveloperSession {
    func pinShift(_ element: Element) -> CGFloat { view.automationPinShift(element) }

    func openMenu(of element: Element, at local: CGPoint?) -> Bool { view.automationMenu(element, at: local) }

    func focus(on element: Element) { view.focus(element) }

    func press(_ key: String) -> Bool { view.automationKey(key) }

    func select(_ index: Int, in element: Element) -> Bool { view.automationSelect(element, index: index) }

    func move(_ element: Element, to index: Int) -> String? { view.automationMove(element, to: index) }
}
