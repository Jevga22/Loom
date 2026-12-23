import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class SearchChromeStateTests: XCTestCase {
    func testPolicyActionsAndTextPresentation() {
        XCTAssertEqual(LoomSearchEditorAction(["name": "activate", "animated": true]), .change(.focus, animated: true))
        XCTAssertEqual(LoomSearchEditorAction(["name": "dismiss"]), .change(.none, animated: false))
        XCTAssertEqual(LoomSearchEditorAction(["name": "refocus"]), .refocus)
        XCTAssertEqual(LoomSearchEditorAction(["name": "clear"]), .clear)
        XCTAssertNil(LoomSearchEditorAction(["name": "ignore"]))
        XCTAssertEqual(LoomSearchChromeState.trimmed("\r a\rb \n\r"), " a\rb \n")
        let model = LoomSearchFieldModel(hasTokens: true)
        XCTAssertEqual(LoomSearchChromeState.typedText(model, editorOnly: false, changing: false), .unfocused(hidePlaceholder: false, shown: true))
        XCTAssertEqual(LoomSearchChromeState.typedText(model, editorOnly: true, changing: true), .editor(publish: false))
        XCTAssertEqual(LoomSearchChromeState.typedText(.init(state: .focus, hasText: true), editorOnly: false, changing: false), .focused(hidePlaceholder: true))
    }

    func testChromePublishesChangedFactsOnly() throws {
        var chrome = LoomSearchChromeState()
        let layout = LoomSearchFieldLayout(size: .zero, placeholderSize: .zero, searchImageSize: .zero, clearSize: .zero, tokensWidth: 28)
        func update(_ loading: Bool) -> Value? {
            chrome.update(model: .init(state: .focus, isLoading: loading), layout: layout, isLeftOriented: false,
                          placeholder: "hint", icon: "search", clear: "clear", background: "surface", radius: 15, spinnerColor: "text")
        }
        guard case let .record(facts)? = update(false) else { return XCTFail() }
        XCTAssertEqual(facts["focused"], .bool(true))
        XCTAssertEqual(facts["tokensWidth"], .double(28))
        XCTAssertEqual(facts["leftInset"], facts["inset"])
        XCTAssertNil(update(false))
        XCTAssertNotNil(update(true))
    }
}
