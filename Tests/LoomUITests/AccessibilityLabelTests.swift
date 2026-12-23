import AppKit
import XCTest
@testable import LoomCompiler
import LoomCore
@testable import LoomUI

final class AccessibilityLabelTests: XCTestCase {
    func testHeadingDisambiguatesOnlyTheControlAfterIt() throws {
        _ = NSApplication.shared
        let source = """
        state hasHeading = true
        VStack {
            Text("FILES").hidden(!hasHeading)
            Button { Text("Open") }
            Button { Text("Open") }
            Text("Preview").hidden(!hasHeading)
            Button { Text("Close") }
        }
        """
        let frame = CGRect(x: 0, y: 0, width: 160, height: 180)
        let view = LoomView(document: try LoomCompiler.compile(source), frame: frame, trust: .app)
        let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        window.contentView = view
        view.updateNow()
        func buttonLabels() -> [String] {
            (view.accessibilityChildren() ?? []).compactMap { item in
                guard let element = item as? NSAccessibilityElement, element.accessibilityRole() == .button else { return nil }
                return element.accessibilityLabel()
            }
        }
        XCTAssertEqual(buttonLabels(), ["Files, Open", "Open", "Close"])
        view.runtime.set("hasHeading", .bool(false))
        view.updateNow()
        XCTAssertEqual(buttonLabels(), ["Open", "Open", "Close"])
    }

    func testSensitiveTextStaysOutOfTheRowAroundItWithoutVoiceOver() throws {
        try XCTSkipIf(NSWorkspace.shared.isVoiceOverEnabled)
        let source = "VStack { HStack { Text(\"Code\"); Text(\"1234\").accessibility(role: \"sensitive\") }.onTap { emit(\"copy\") } }"
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 160, height: 60), trust: .app)
        view.updateNow()
        let row = try XCTUnwrap(view.runtime.root.layoutChildren.first)
        let info = view.accessibilityInfo(for: row, prefix: "")
        XCTAssertEqual(info.label, "Code")
        XCTAssertNil(info.value)
    }

    func testMarkdownLinksFollowTheCurrentTextOnAnExistingAccessibilityElement() throws {
        _ = NSApplication.shared
        let source = """
        state message = " [Guide](guide) "
        state opened = ""
        VStack {
            Text(message).markdown().onLink { opened = url }
            Text("[More](details)").markdown().onTap { opened = "row" }.onLink { opened = url }
        }
        """
        let frame = CGRect(x: 0, y: 0, width: 320, height: 100)
        let view = LoomView(document: try LoomCompiler.compile(source), frame: frame, trust: .app)
        let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        window.contentView = view
        view.updateNow()
        let rows = try XCTUnwrap(view.accessibilityChildren() as? [LoomAccessibilityElement])
        XCTAssertEqual(rows.count, 2)
        let tappable = try XCTUnwrap(rows.last)
        XCTAssertEqual(tappable.accessibilityRole(), .group)
        let link = try XCTUnwrap(tappable.accessibilityChildren()?.first as? LoomAccessibilityElement)
        XCTAssertTrue(link.accessibilityPerformPress())
        XCTAssertEqual(view.runtime.value(of: "opened"), .string("details"))
        XCTAssertTrue(tappable.accessibilityPerformPress())
        XCTAssertEqual(view.runtime.value(of: "opened"), .string("row"))

        let row = try XCTUnwrap(rows.first)
        XCTAssertEqual(row.accessibilityRole(), .link)
        XCTAssertEqual(row.accessibilityLabel(), "Guide")
        XCTAssertNil(row.accessibilityChildren())
        XCTAssertTrue(row.accessibilityPerformPress())
        XCTAssertEqual(view.runtime.value(of: "opened"), .string("guide"))

        view.runtime.set("message", .string("📚 **Read** [A](first) or [東京](second)"))
        _ = view.runtime.flush()
        XCTAssertEqual(row.accessibilityRole(), .group)
        XCTAssertEqual(row.accessibilityLabel(), "📚 Read A or 東京")
        XCTAssertNil(row.accessibilityValue())
        let links = try XCTUnwrap(row.accessibilityChildren() as? [LoomAccessibilityElement])
        XCTAssertEqual(links.compactMap { $0.accessibilityLabel() }, ["A", "東京"])
        XCTAssertEqual(links.compactMap { $0.link?.range }, [NSRange(location: 8, length: 1), NSRange(location: 13, length: 2)])
        view.updateNow()
        XCTAssertTrue(try XCTUnwrap(links.last).accessibilityPerformPress())
        XCTAssertEqual(view.runtime.value(of: "opened"), .string("second"))

        view.runtime.set("message", .string("**Done**"))
        view.updateNow()
        XCTAssertEqual(row.accessibilityRole(), .staticText)
        XCTAssertEqual(row.accessibilityLabel(), "Done")
        XCTAssertEqual(row.accessibilityValue() as? String, "Done")
        XCTAssertNil(row.accessibilityChildren())
    }

    private func elements(_ source: String) throws -> (LoomView, [LoomAccessibilityElement]) {
        _ = NSApplication.shared
        let frame = CGRect(x: 0, y: 0, width: 320, height: 200)
        let view = LoomView(document: try LoomCompiler.compile(source), frame: frame, trust: .app)
        let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        addTeardownBlock { window.close() }
        window.contentView = view
        view.updateNow()
        return (view, (view.accessibilityChildren() ?? []).compactMap { $0 as? LoomAccessibilityElement })
    }

    func testVoiceOverOffersTheSwipeActionsOfARow() throws {
        for (row, names) in [("", ["Pin", "Mute", "Delete"]), (".onTap { }.accessibilityAction(\"Mute\") { log = log + [\"own\"] }", ["Pin", "Delete", "Mute"])] {
            let (view, items) = try elements("""
            state log = []
            HStack { Text("Anna"); Spacer() }.fillWidth()\(row)
                .reveal(leading: [["id": "pin", "title": "Pin"]], trailing: [["id": "mute", "title": "Mute"], ["id": "delete", "title": "Delete"]]) { log = log + [action] }
            """)
            let actions = items.first?.accessibilityCustomActions() ?? []
            XCTAssertEqual(actions.map(\.name), names, row)
            XCTAssertEqual(actions.first?.handler?(), true, row)
            view.updateNow()
            XCTAssertEqual(view.runtime.value(of: "log"), .list([.string("pin")]), row)
        }
    }

    func testAViewWithOnlyALabelIsReadUnlessItHoldsReadableViews() throws {
        let (_, items) = try elements("""
        VStack(spacing: 12) {
            ZStack(alignment: .leading) {
                Rect().fill(.track).fillWidth().frame(height: 8)
                Rect().fill(.accent).frame(width: "50%", height: 8)
            }.fillWidth().accessibilityLabel("Progress").accessibilityValue("Step 2 of 4")
            Rect().frame(width: 20, height: 20).onDrag { }.accessibilityLabel("Handle").accessibilityAction("Move up") { }
            VStack { Text("Anna") }.accessibilityLabel("Contact")
            VStack { TimePicker(time: ["hours": 9, "minutes": 30]) }.accessibilityLabel("Alarm")
            \(String(repeating: "VStack { ", count: 30))Text("Deep")\(String(repeating: " }.accessibilityLabel(\"Group\")", count: 30))
        }
        """)
        XCTAssertEqual(items.map { $0.accessibilityLabel() }, ["Progress", "Handle", "Anna", "Deep"])
        XCTAssertEqual(items.first?.accessibilityValue() as? String, "Step 2 of 4")
        XCTAssertEqual(items.dropFirst().first?.accessibilityCustomActions()?.map(\.name), ["Move up"])
    }

    func testAnExplicitValueOfATextAndAStepSliderIsRead() throws {
        let (_, items) = try elements("""
        state size = 1
        VStack {
            Text("5").accessibility("Unread", value: "5 messages")
            Text("Agree").accessibility(role: "checkBox", value: true)
            StepSlider(value: size, steps: ["S", "M"]).onChange { size = newValue }.accessibility("Size", value: "13 points")
            Text("Plain")
        }
        """)
        XCTAssertEqual(items.first?.accessibilityLabel(), "Unread")
        XCTAssertEqual(items.first?.accessibilityValue() as? String, "5 messages")
        XCTAssertEqual(items.dropFirst().first?.accessibilityValue() as? Int, 1)
        XCTAssertEqual(items.dropFirst(2).first?.accessibilityValue() as? String, "13 points")
        XCTAssertEqual(items.last?.accessibilityValue() as? String, "Plain")
    }

    func testASwitchWithATitleIsNamedByIt() throws {
        let (_, items) = try elements("""
        state on = true
        VStack { Toggle("Wi-Fi", isOn: $on); Toggle("Wi-Fi", isOn: $on).accessibilityLabel("Wireless") }
        """)
        XCTAssertEqual(items.map { $0.accessibilityLabel() }, ["Wi-Fi", "Wireless"])
    }
}
