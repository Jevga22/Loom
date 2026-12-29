import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class PictureMeasureTests: XCTestCase {
    private final class Album: TextMeasurer {
        var sizes: [String: CGSize]
        private(set) var asked: [String] = []
        private(set) var placed: [String] = []
        private(set) var texts: [String] = []

        init(_ sizes: [String: CGSize] = [:]) { self.sizes = sizes }

        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            texts.append(element.style.text)
            let width = CGFloat(element.style.text.count) * 7
            return width <= maxWidth ? CGSize(width: width, height: 16) : CGSize(width: maxWidth, height: 16 * (width / max(1, maxWidth)).rounded(.up))
        }

        func imageSize(_ element: Element) -> CGSize {
            asked.append(element.style.image)
            return sizes[element.style.image] ?? CGSize(width: 20, height: 20)
        }

        func imagePlaced(_ element: Element) { placed.append(element.style.image) }

        func firstBaseline(_ element: Element) -> CGFloat? { element.kind == .text ? 12 : nil }
    }

    private let screen = CGSize(width: 300, height: 400)

    private func frames(_ element: Element) -> [CGRect] {
        element.style.hidden ? [] : [element.frame] + element.children.flatMap(frames)
    }

    private struct Generator {
        var state: UInt64

        mutating func next(_ upperBound: Int) -> Int {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            return Int((state >> 33) % UInt64(upperBound))
        }

        mutating func pick<T>(_ list: [T]) -> T { list[next(list.count)] }
        mutating func length() -> String { pick(["40", "100", "160", "n0", "n1"]) }
        mutating func flag() -> String { pick(["b0", "b1", "b2"]) }

        mutating func fill() -> String {
            switch next(6) {
            case 0: return ".fillWidth()"
            case 1: return ".fillHeight()"
            case 2: return ".frame(maxWidth: \(flag()) ? .infinity : \(length())).fillHeight()"
            default: return ".fillWidth().fillHeight()"
            }
        }

        mutating func box() -> String {
            switch next(8) {
            case 0: return ""
            case 1: return fill()
            case 2: return ".frame(width: \(length()))"
            case 3: return ".frame(width: \"50%\").aspect(\(pick(["1", "2"])))"
            case 4: return ".frame(width: \"100%\", height: \(length()))"
            case 5: return ".frame(width: \(flag()) ? \(length()) : nil, height: \(length()))"
            default: return ".frame(width: \(length()), height: \(length()))"
            }
        }

        mutating func extra() -> String { pick(["", "", ".padding(5)", ".margin(3)", ".aspect(1.5)", ".alignSelf(.bottomTrailing)", ".frame(minWidth: 60)", ".hidden(\(flag()))"]) }
        mutating func picture() -> String { "Image(\(pick(["p0", "p1", "\"large\"", "\"unknown\""])))" + (next(5) == 0 ? box() : fill()) + extra() }

        mutating func view(_ depth: Int) -> String {
            guard depth < 5, next(4) > 0 else { return pick([picture(), picture(), "Text(s0)" + extra(), "Rect()" + fill(), "Circle()" + box()]) }
            let content = (0...next(3)).map { _ in view(depth + 1) }.joined(separator: "\n")
            switch next(8) {
            case 0: return "VStack(spacing: 4, alignment: .leading) {\n\(content)\n}" + box() + extra()
            case 1: return "HStack(spacing: 4, alignment: \(pick([".top", ".firstBaseline"]))) {\n\(content)\n}" + box() + extra()
            case 2: return "Grid(columns: 2, spacing: 4) {\n\(content)\n}" + box()
            case 3: return "if \(flag()) {\n\(content)\n} else {\n\(view(depth + 1))\n}"
            default: return "ZStack(alignment: \(pick([".center", ".topLeading"]))) {\n\(content)\n}" + box() + extra()
            }
        }
    }

    func testRandomPicturesLayOutLikeAFreshRuntime() throws {
        let sizes = ["small": CGSize(width: 12, height: 8), "large": CGSize(width: 500, height: 320), "wide": CGSize(width: 240, height: 33.5)]
        for seed in 0..<250 {
            var generator = Generator(state: 0x7a11_51ed_270b_0000 &+ UInt64(seed) &* 0x9e37_79b9_7f4a_7c15)
            let source = """
            state n0 = 70
            state n1 = 120
            state b0 = true
            state b1 = false
            state b2 = true
            state p0 = "small"
            state p1 = "large"
            state s0 = "caption"
            VStack(spacing: 4, alignment: .leading) {
            \(generator.view(0))
            \(generator.view(0))
            }
            """
            let document = try LoomCompiler.compile(source)
            var state: [String: Value] = [:]
            let session = LoomLayoutSession(document: document, measurer: Album(sizes))
            for step in 0..<20 {
                let name = generator.pick(["n0", "n1", "b0", "b1", "b2", "p0", "p1", "s0"])
                switch name.first {
                case "n": state[name] = .int(generator.pick([0, 30, 70, 120, 260]))
                case "b": state[name] = .bool(generator.next(2) == 0)
                case "p": state[name] = .string(generator.pick(["small", "large", "wide", "unknown"]))
                default: state[name] = .string(generator.pick(["", "caption", "a caption long enough to need more than one line"]))
                }
                session.runtime.set(name, try XCTUnwrap(state[name]))
                let updated = frames(session.layout(in: screen))
                let fresh = frames(LoomLayoutSession(document: document, state: state, measurer: Album(sizes)).layout(in: screen))
                guard updated == fresh else {
                    XCTFail("seed \(seed), step \(step), \(name)\n\(source)")
                    break
                }
            }
        }
    }
}
