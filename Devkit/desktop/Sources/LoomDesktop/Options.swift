import Foundation
import LoomCore
import LoomRenderer

struct Options {
    enum Step {
        case click(Double, Double), tap(String), select(CGPoint, CGPoint, clicks: UInt32), menu(Double, Double), hover(Double, Double), scroll(Double, Double, Double, Double), swipe(Double, Double, Double), pinch(Double, Double, Double), type(String), key(String), keyDown(String), keyUp(String), preedit(String, UInt32, UInt32), commit(String), files(Double, Double, [String], released: Bool), mouse(UInt32, Double, Double), wait(Double)
    }

    var size: CGSize?
    private(set) var hasExplicitSize = false
    var minimumSize: CGSize?
    var place: URL?
    var scale = 2.0
    var shot: String?
    var element: String?
    var tree: URL?
    var steps: [Step] = []
    var verbose = false
    var glass: GlassBackend?

    var followsSystem: Bool { shot == nil }

    init(_ arguments: [String]) throws {
        var rest = arguments[...]
        func numbers(_ text: String, _ count: Int, _ name: String) throws -> [Double] {
            let parts = text.split(omittingEmptySubsequences: false, whereSeparator: { $0 == "," || $0 == "x" })
            let invalid = Failure("\(name) needs \(count) numbers")
            guard parts.count == count else { throw invalid }
            return try parts.map {
                guard let value = Double($0), value.isFinite else { throw invalid }
                return value
            }
        }
        while let argument = rest.popFirst() {
            guard argument.hasPrefix("--") else { throw Failure("this program opens its own screens") }
            if argument == "--verbose" {
                verbose = true
                continue
            }
            guard let value = rest.popFirst() else { throw Failure("\(argument) needs a value") }
            switch argument {
            case "--size":
                hasExplicitSize = true
                let v = try numbers(value, 2, argument)
                size = CGSize(width: v[0], height: v[1])
            case "--min-size":
                let v = try numbers(value, 2, argument)
                minimumSize = CGSize(width: v[0], height: v[1])
            case "--place": place = URL(fileURLWithPath: value)
            case "--scale": scale = try numbers(value, 1, argument)[0]
            case "--shot": shot = value
            case "--element": element = value
            case "--tree": tree = URL(fileURLWithPath: value)
            case "--click": let v = try numbers(value, 2, argument); steps.append(.click(v[0], v[1]))
            case "--tap": steps.append(.tap(value))
            case "--select": let v = try numbers(value, 5, argument); steps.append(.select(CGPoint(x: v[0], y: v[1]), CGPoint(x: v[2], y: v[3]), clicks: UInt32(max(1, min(3, v[4])))))
            case "--menu": let v = try numbers(value, 2, argument); steps.append(.menu(v[0], v[1]))
            case "--hover": let v = try numbers(value, 2, argument); steps.append(.hover(v[0], v[1]))
            case "--scroll": let v = try numbers(value, 4, argument); steps.append(.scroll(v[0], v[1], v[2], v[3]))
            case "--swipe": let v = try numbers(value, 3, argument); steps.append(.swipe(v[0], v[1], v[2]))
            case "--pinch": let v = try numbers(value, 3, argument); steps.append(.pinch(v[0], v[1], v[2]))
            case "--type": steps.append(.type(value))
            case "--key": steps.append(.key(value))
            case "--key-down": steps.append(.keyDown(value))
            case "--key-up": steps.append(.keyUp(value))
            case "--commit": steps.append(.commit(value))
            case "--preedit":
                steps.append(Self.preedit(value))
            case "--drag", "--drop":
                let parts = value.split(separator: ",", omittingEmptySubsequences: false).map(String.init)
                let paths = parts.dropFirst(2)
                guard !paths.isEmpty, !paths.contains("") else { throw Failure("\(argument) needs x,y,path") }
                guard paths.allSatisfy({ !$0.utf8.contains(10) }) else { throw Failure("\(argument) paths cannot contain newlines") }
                let v = try numbers(parts[0] + "," + parts[1], 2, argument)
                steps.append(.files(v[0], v[1], Array(paths), released: argument == "--drop"))
            case "--glass":
                guard let chosen = GlassBackend(rawValue: value) else { throw Failure("--glass needs gpui or flat") }
                glass = chosen
            case "--mouse-down", "--mouse-drag", "--mouse-up":
                let v = try numbers(value, 2, argument)
                steps.append(.mouse(argument == "--mouse-down" ? 1 : argument == "--mouse-drag" ? 3 : 2, v[0], v[1]))
            case "--wait": steps.append(.wait(try numbers(value, 1, argument)[0]))
            default: throw Failure("unknown option \(argument)")
            }
        }
        if element != nil, shot == nil { throw Failure("--element needs --shot") }
        if tree != nil, shot == nil { throw Failure("--tree needs --shot") }
    }

    private static func preedit(_ value: String) -> Step {
        guard let mark = value.lastIndex(of: "@") else { return .preedit(value, .max, .max) }
        let offsets = value[value.index(after: mark)...].split(separator: ",", omittingEmptySubsequences: false)
        guard offsets.count == 2, let start = Double(offsets[0]), let end = Double(offsets[1]),
              start.isFinite, end.isFinite else { return .preedit(value, .max, .max) }
        let lower = UInt32(max(0, min(1_048_576, start)))
        let upper = UInt32(max(0, min(1_048_576, end)))
        return .preedit(String(value[..<mark]), lower, upper)
    }
}
