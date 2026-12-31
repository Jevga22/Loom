#if DEBUG
import CLoomBridge
import LoomBridge
import Foundation
import LoomCore
import LoomUI

public final class LoomLiveStubs {
    public static var shared: LoomLiveStubs?

    public struct Event {
        public let function: String
        public let kind: LoomFunction.Kind
        public let arguments: [Value]
        public let screen: String?
        public let mock: String?
        public let warning: String?

        public var call: String {
            "\(function)(\(arguments.map(LoomLiveStubs.describe).joined(separator: ", ")))"
        }

        public var line: String {
            warning.map { "stub: \(call): \($0)" } ?? "stub: \(call)"
        }

        public var json: [String: Any] {
            var out: [String: Any] = ["function": function, "kind": kind.name, "arguments": arguments.map(\.json), "line": line]
            if let screen { out["screen"] = screen }
            if let mock { out["mock"] = mock }
            if let warning { out["warning"] = warning }
            return out
        }
    }

    private struct Mocks {
        let file: String
        let libraries: [String: LoomMockSession.Script]
        let problem: String?
    }

    private final class Subscription {
        let function: LoomFunction
        let arguments: [Value]
        let screen: String?
        let emit: (Value) -> Void
        var cancelled = false
        var delivery = 0

        init(function: LoomFunction, arguments: [Value], screen: String?, emit: @escaping (Value) -> Void) {
            self.function = function
            self.arguments = arguments
            self.screen = screen
            self.emit = emit
        }
    }

    private let declarations: () -> LoomLibraries
    private let openScreens: () -> [String]
    private let mockURL: (String) -> URL?
    private let screenID: (LoomCall) -> String?
    private let report: (Event, LoomCall?) -> Void
    private let lock = NSLock()
    private var built: (declarations: LoomLibraries, stubs: LoomLibraries)?
    private var mockCache: [String: Mocks?] = [:]
    private let clock = try? LoomBridgeObject(loom_mock_open())
    private var subscriptions: [Subscription] = []
    private var history: [Event] = []
    private var observers: [LoomLiveRevisions.Subscription] = []
    public static let historyLimit = 200

    public init(declarations: @escaping () -> LoomLibraries, openScreens: @escaping () -> [String], mockURL: @escaping (String) -> URL?,
                screenID: @escaping (LoomCall) -> String?, report: @escaping (Event, LoomCall?) -> Void) {
        self.declarations = declarations
        self.openScreens = openScreens
        self.mockURL = mockURL
        self.screenID = screenID
        self.report = report
    }

    public convenience init(registry: LoomLiveRegistry, screenID: @escaping (LoomCall) -> String?, report: @escaping (Event, LoomCall?) -> Void) {
        self.init(declarations: { [weak registry] in registry?.libraries ?? LoomLibraries() }, openScreens: { [weak registry] in registry?.openScreenIDs ?? [] },
                  mockURL: { [weak registry] in registry?.mockURL(for: $0) }, screenID: screenID, report: report)
        observers = [
            registry.observeMocks { [weak self] in self?.mocksChanged() },
            registry.observeLibraries { [weak self] in self?.forgetReports() }
        ]
    }

    public var libraries: LoomLibraries {
        let current = declarations()
        lock.lock()
        defer { lock.unlock() }
        if let built, built.declarations === current { return built.stubs }
        let stubs = makeStubs(current)
        built = (current, stubs)
        return stubs
    }

    public var events: [Event] { lock.withLock { history } }

    public func mocksChanged() {
        lock.lock()
        mockCache = [:]
        if let clock { loom_mock_reset(clock.id, 1) }
        subscriptions.removeAll { $0.cancelled }
        let live = subscriptions
        lock.unlock()
        for subscription in live { deliver(subscription, call: nil) }
    }

    private func forgetReports() {
        if let clock { lock.withLock { loom_mock_reset(clock.id, 0) } }
    }

    private func makeStubs(_ declarations: LoomLibraries) -> LoomLibraries {
        let engine = Set(LoomLibraries.standard.libraries.keys)
        let hosted = declarations.libraries.values.filter { !engine.contains($0.name) }.sorted { $0.name < $1.name }
        let stubs = LoomLibraries()
        for library in hosted { stubs.declare(library) }
        for library in hosted {
            for function in library.functions {
                switch function.kind {
                case .pure:
                    let empty = Self.empty(function.returnType)
                    stubs.implement(function.name) { [weak self] arguments in
                        guard let self else { return .null }
                        return self.response(function, arguments, screen: nil, call: nil)?.value ?? empty
                    }
                case .action:
                    stubs.implementAction(function.name) { [weak self] arguments, call in self?.action(function, arguments, call) }
                case .source:
                    stubs.implementSource(function.name) { [weak self] arguments, call, emit in self?.source(function, arguments, call, emit) ?? {} }
                case .async:
                    let empty = Self.empty(function.returnType)
                    stubs.implementAsync(function.name) { [weak self] arguments, call in
                        guard let self else { return call.reply(.null) }
                        self.async(function, arguments, call, empty)
                    }
                }
            }
        }
        return stubs
    }

    private func mocks(of id: String) -> Mocks? {
        if let cached = lock.withLock({ mockCache[id] }) { return cached }
        let loaded: Mocks?
        if let url = mockURL(id) {
            do {
                let screen = url.deletingPathExtension().deletingPathExtension().appendingPathExtension("loom")
                loaded = try Mocks(file: url.lastPathComponent, libraries: LoomMockSession.Script.bind(LoomScenarioFile.defaultLibraries(beside: screen), live: true), problem: nil)
            } catch {
                loaded = Mocks(file: url.lastPathComponent, libraries: [:], problem: "\(url.lastPathComponent) is invalid: \(error)")
            }
        } else {
            loaded = nil
        }
        lock.withLock { mockCache[id] = loaded }
        return loaded
    }

    private func lookup(_ name: String, screen: String?) -> (script: LoomMockSession.Script?, screen: String?, mock: String?, warning: String?) {
        if let screen {
            guard let mocks = mocks(of: screen) else { return (nil, screen, nil, "no \(screen).mock.json") }
            if let problem = mocks.problem { return (nil, screen, mocks.file, problem) }
            guard let script = mocks.libraries[name] else { return (nil, screen, mocks.file, "no \(name) in \(mocks.file) libraries") }
            return (script, screen, mocks.file, nil)
        }
        for id in openScreens() {
            guard let mocks = mocks(of: id), let script = mocks.libraries[name] else { continue }
            return (script, id, mocks.file, nil)
        }
        return (nil, nil, nil, "no open screen's mock.json has \(name) in libraries")
    }

    private func emitReport(_ event: Event, call: LoomCall?, once: Bool) {
        lock.lock()
        if once {
            let key = [event.kind.name, event.screen ?? "", event.function, event.warning ?? ""].joined(separator: "\u{1}")
            guard let clock, loom_mock_report(clock.id, key, key.utf8.count) != 0 else {
                lock.unlock()
                return
            }
        }
        history.append(event)
        if history.count > Self.historyLimit { history.removeFirst(history.count - Self.historyLimit) }
        lock.unlock()
        report(event, call)
    }

    private func response(_ function: LoomFunction, _ arguments: [Value], screen: String?, call: LoomCall?) -> LoomMockSession.Response? {
        let found = lookup(function.name, screen: screen)
        let warning = function.kind == .action ? nil : found.warning
        let event = Event(function: function.name, kind: function.kind, arguments: arguments, screen: found.screen, mock: found.mock, warning: warning)
        emitReport(event, call: call, once: warning != nil || function.kind == .pure || function.kind == .source)
        let key = (found.screen ?? "") + "\u{1}" + function.name
        return found.script?.reply(key: key, clock: clock, repeatLast: true, advance: function.kind != .pure)
    }

    private func action(_ function: LoomFunction, _ arguments: [Value], _ call: LoomCall) {
        guard let response = response(function, arguments, screen: screenID(call), call: call) else { return }
        response.messages(arguments) { delay, event, payload in
            DispatchQueue.main.asyncAfter(deadline: .now() + delay / 1000) { call.send(event, payload.asList ?? []) }
        }
    }

    private func source(_ function: LoomFunction, _ arguments: [Value], _ call: LoomCall, _ emit: @escaping (Value) -> Void) -> () -> Void {
        let subscription = Subscription(function: function, arguments: arguments, screen: screenID(call), emit: emit)
        lock.lock()
        subscriptions.removeAll { $0.cancelled }
        subscriptions.append(subscription)
        lock.unlock()
        deliver(subscription, call: call)
        return { subscription.cancelled = true }
    }

    private func deliver(_ subscription: Subscription, call: LoomCall?) {
        subscription.delivery += 1
        let delivery = subscription.delivery
        guard let response = response(subscription.function, subscription.arguments, screen: subscription.screen, call: call) else { return }
        if let value = response.value { subscription.emit(value) }
        response.messages(nil) { delay, _, value in
            DispatchQueue.main.asyncAfter(deadline: .now() + delay / 1000) {
                if !subscription.cancelled, subscription.delivery == delivery { subscription.emit(value) }
            }
        }
    }

    private func async(_ function: LoomFunction, _ arguments: [Value], _ call: LoomCall, _ empty: Value) {
        let response = response(function, arguments, screen: screenID(call), call: call)
        DispatchQueue.main.asyncAfter(deadline: .now() + (response?.delay ?? 0) / 1000) {
            if let failure = response?.failure { call.fail(failure) } else { call.reply(response?.value ?? empty) }
        }
    }

    private static let emptyTypes: [String: Value] = [
        "string": .string(""), "text": .string(""), "int": .int(0), "integer": .int(0),
        "double": .double(0), "number": .double(0), "float": .double(0), "bool": .bool(false), "boolean": .bool(false),
        "list": .list([]), "array": .list([]), "record": .record(LoomRecord()), "object": .record(LoomRecord()), "map": .record(LoomRecord()),
    ]

    public static func empty(_ type: String?) -> Value {
        guard let type else { return .null }
        let u = type.unicodeScalars, keep: (Unicode.Scalar) -> Bool = { !$0.properties.isWhitespace || $0 == "\n" || $0 == "\r" }
        let a = u.firstIndex(where: keep) ?? u.endIndex, b = u[a...].lastIndex(where: keep).map(u.index(after:)) ?? a
        let k = String(u[a..<b])
        return k.hasSuffix("?") ? .null : emptyTypes[String(decoding: k.utf8.map { $0 >= 65 && $0 <= 90 ? $0 + 32 : $0 }, as: UTF8.self)]
            ?? (k.hasPrefix("[") ? .list([]) : k.hasPrefix("{") ? .record(LoomRecord()) : .null)
    }

    static func describe(_ value: Value) -> String {
        let object = value.json
        guard JSONSerialization.isValidJSONObject([object]),
              let data = try? JSONSerialization.data(withJSONObject: [object], options: [.sortedKeys]) else { return value.text }
        let text = String(decoding: data, as: UTF8.self)
        let inner = String(text.dropFirst().dropLast())
        return inner.count > 120 ? String(inner.prefix(117)) + "…" : inner
    }
}
#endif
