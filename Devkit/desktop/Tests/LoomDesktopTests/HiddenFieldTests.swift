@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class HiddenFieldTests: DesktopTextTestCase {
    private let ways = ["click", "app"]
    private let secure = [(".secure(hidden)", ", text: $word"), (".secure(hidden)", "")]
    private let role = [(".secretField(hidden ? \"key\" : \"\")", ""), (".secretField(hidden ? \"key\" : \"\").secure(hidden)", "")]

    private func page(_ modifiers: String, _ binding: String, _ way: String) throws -> Screen {
        let screen = try open("state hidden = false\nstate word = \"\"\nVStack { TextField(\"Input\"\(binding))\(modifiers).id(\"field\").fillWidth(); TextField(\"Other\").id(\"other\").fillWidth() }")
        let e = try element(screen, "field")
        if way == "click" { screen.click(screen.window(e).apply(CGPoint(x: 30, y: e.frame.height / 2))) } else { XCTAssertTrue(screen.focus(on: "field")) }
        draw(screen)
        type("open", screen)
        return screen
    }

    private func draw(_ screen: Screen) { for _ in 0..<2 { screen.frame(size, scale: 1, time: 0) } }

    private func type(_ text: String, _ screen: Screen) {
        for letter in text { screen.type(String(letter)) }
        draw(screen)
    }

    private func hide(_ hidden: Bool, _ screen: Screen) {
        screen.runtime.set("hidden", .bool(hidden))
        draw(screen)
    }

    private func length(_ screen: Screen) -> Int { screen.accessNodes().first?.value.count ?? -1 }

    func testAPageThatClosesWhileItsFieldIsHiddenLeavesNothing() throws {
        for (modifiers, binding) in secure + role {
            for way in ways {
                let name = "\(modifiers) \(binding) \(way)"
                weak var closed: Screen?
                weak var texts: FieldTexts?
                func visit() throws {
                    let screen = try page(modifiers, binding, way)
                    (closed, texts) = (screen, screen.painter.texts)
                    hide(true, screen)
                    screen.unfocus()
                }
                try visit()
                XCTAssertNil(closed, name)
                XCTAssertNil(texts, name)
                let next = try page(modifiers, binding, way)
                XCTAssertEqual(length(next), 4, name)
            }
        }
    }
}
