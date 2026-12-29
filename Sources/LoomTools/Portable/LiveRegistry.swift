#if DEBUG
import CLoomBridge
import Foundation
import LoomBridge
import LoomCompiler
import LoomCore
import LoomUI

public final class LoomLiveRegistry {
    public static var shared: LoomLiveRegistry?

    public typealias CheckoutCompiler = ([UInt8]) -> [UInt8]?
    private let checkoutCompiler: CheckoutCompiler?
    private var compilerLibraries: (revision: Int, data: [UInt8])?

    private func compileCheckout(_ compile: CheckoutCompiler, source: String, id: String, prelude: String, libraries: LoomLibraries, revision: Int, modules: LoomModuleResolver) throws -> Document {
        var request = [UInt8]()
        func append<Bytes: Collection>(_ bytes: Bytes) where Bytes.Element == UInt8 {
            let size = UInt32(bytes.count)
            for shift in [0, 8, 16, 24] { request.append(UInt8(truncatingIfNeeded: size >> shift)) }
            request.append(contentsOf: bytes)
        }
        if let known = compilerLibraries, known.revision == revision {
            request = known.data
        } else {
            for library in libraries.libraries.values { append(try LoomLibraryManifest.data(library)) }
            append(Data())
            compilerLibraries = (revision, request)
        }
        append(source.utf8)
        append(id.utf8)
        append(prelude.utf8)
        for _ in 0 ... 256 {
            guard let answer = compile(request), let status = answer.first else { break }
            if status == 1 { return try Document(data: Data(answer.dropFirst()), limits: .bundled) }
            if status == 0 { throw LoomOverrideError(String(decoding: answer.dropFirst(), as: UTF8.self)) }
            let pair = answer.dropFirst().split(separator: 0, omittingEmptySubsequences: false)
            guard status == 2, pair.count == 2 else { break }
            let path = String(decoding: pair[0], as: UTF8.self), importer = String(decoding: pair[1], as: UTF8.self)
            let module = try LoomBuiltinModules.text(path).map { LoomModuleSource(id: path, text: $0) } ?? modules(path, importer.isEmpty ? nil : importer)
            append(path.utf8)
            append(importer.utf8)
            append(module.id.utf8)
            append(module.text.utf8)
        }
        throw LoomOverrideError("Invalid checkout compiler response")
    }

    public let revisions = LoomLiveRevisions()
    public let root: URL
    private let bundledPrelude: String
    private let readPrelude: () -> String?
    private var currentPrelude: String
    private let readStrings: () -> [String: [String: String]]?
    private var strings: [String: [String: String]] = [:]
    private var appearance = Appearance()
    private let appearanceId = ".appearance"
    private let preludeId = ".prelude"
    private let librariesId = ".libraries"
    private let mocksId = ".mocks"
    private let sourcePrefix = ".source:"

    private struct Appearance: Decodable, Equatable {
        var colors: [String: String]?
        var fonts: [String: Font]?

        struct Font: Decodable, Equatable {
            let size: CGFloat
            let weight: String
        }
    }

    private let tooling: LoomHostTooling
    private var themeURL: URL? { tooling.themeOverridePath.map { root.appendingPathComponent($0) } }
    private let rules: LoomLiveRules

    public var prelude: String { locked { currentPrelude } }
    private let bundledLibraries: LoomLibraries
    private var currentLibraries: LoomLibraries
    private var librariesRevision = 0
    private var librariesAreBundled = true
    private var serviceRefused = false
    private let readLibraries: () -> LoomLibraries?

    public var libraries: LoomLibraries { locked { currentLibraries } }

    public var declarationsChanged: Bool { locked { !librariesAreBundled } }
    private let queue = DispatchQueue(label: "loom.checkout", qos: .userInitiated)
    private let lock = NSLock()
    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }
    private var registered: [String: URL] = [:]
    private var paths: [String: URL] = [:]
    private var baselines: [String: Baseline] = [:]
    private var events: LoomSourceEvents?
    private var pendingFlush: DispatchWorkItem?

    private struct Baseline {
        let data: Data
        let document: Document
    }

    private static let compileStackSize = 16 << 20

    private final class CompileOutcome<Value> {
        var result: Result<Value, Error>?
    }

    private static func onCompileThread<Value>(_ compile: @escaping () throws -> Value) throws -> Value {
        let outcome = CompileOutcome<Value>()
        let done = DispatchSemaphore(value: 0)
        let thread = Thread {
            outcome.result = autoreleasepool { Result(catching: compile) }
            done.signal()
        }
        thread.name = "loom.checkout.compile"
        thread.stackSize = compileStackSize
        thread.qualityOfService = .userInitiated
        thread.start()
        done.wait()
        guard let result = outcome.result else { throw LoomCompilation.Failure(message: "the compile thread returned nothing", transient: true) }
        return try result.get()
    }

    public init(root: URL, prelude: String, preludePath: String? = nil, preludeFamiliesPath: String? = nil, libraries: LoomLibraries, readPrelude: @escaping () -> String? = { nil },
                librariesPath: String? = nil, readLibraries: @escaping () -> LoomLibraries? = { nil },
                readStrings: @escaping () -> [String: [String: String]]? = { nil }, tooling: LoomHostTooling = LoomHostProfile.current.tooling,
                debounce: TimeInterval = 0.15, longestDelay: TimeInterval = 1, checkoutCompiler: CheckoutCompiler? = nil) {
        self.checkoutCompiler = checkoutCompiler
        self.root = Self.canonicalURL(root)
        self.tooling = tooling
        self.bundledPrelude = prelude
        self.currentPrelude = prelude
        self.readPrelude = readPrelude
        let canonicalRoot = self.root
        let absolute = { (path: String) in canonicalRoot.appendingPathComponent(path).path }
        self.rules = LoomLiveRules(watch: try? LoomBridgeObject(loom_live_open(debounce, longestDelay)), themePath: tooling.themeOverridePath.map(absolute), preludePath: preludePath.map(absolute),
                                   librariesPath: librariesPath.map(absolute), preludeFamiliesDirectory: preludeFamiliesPath.map { absolute($0) + "/" })
        self.readStrings = readStrings
        self.bundledLibraries = libraries
        self.currentLibraries = libraries
        self.readLibraries = readLibraries

        let directories = tooling.sourceDirectories.map { self.root.appendingPathComponent($0).path }
            .filter { FileManager.default.fileExists(atPath: $0) }
        events = LoomSourceEvents(directories, on: queue) { [weak self] in self?.received($0, rescan: $1) }
        queue.async { [weak self] in
            guard let self else { return }
            self.indexSources()
            self.reloadPrelude()
            if self.reloadLibraries() { self.reload(Set(self.registeredIDs).union(self.revisions.snapshotIDs)) }
            for id in self.revisions.observedIDs where id.hasPrefix(self.sourcePrefix) {
                self.revisions.notify(id: id)
            }
            self.reloadAppearance()
            if self.events == nil { self.keepPolling() }
        }
    }

    public func sourceURL(for id: String) -> URL? { locked { paths[id] } }

    public func checkoutSource(for id: String) -> String? {
        guard let path = sourceURL(for: id), let bytes = try? rules.input("source", ["root": root.path, "path": path.path]) else { return nil }
        return String(decoding: bytes, as: UTF8.self)
    }

    public func observeLibraries(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: librariesId, handler)
    }

    public func observeMocks(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: mocksId, handler)
    }

    public var openScreenIDs: [String] { revisions.observedIDs.filter { !$0.hasPrefix(".") }.sorted() }

    public func mockURL(for id: String) -> URL? {
        guard let source = sourceURL(for: id) else { return nil }
        let stem = source.deletingPathExtension()
        return ["mock.json", "mock.loom"].map { stem.appendingPathExtension($0) }.first { FileManager.default.fileExists(atPath: $0.path) }
    }

    private var registeredIDs: [String] { locked { Array(registered.keys) } }

    public func register(id: String, bundledSource: URL) {
        let added = locked {
            guard registered[id] == nil else { return false }
            registered[id] = bundledSource
            return true
        }
        if added { queue.async { [weak self] in self?.reload([id]) } }
    }

    public var liveAppearance: LoomUIContext.LiveAppearance { .init(theme: theme, observe: observeAppearance) }

    private func observeAppearance(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: appearanceId, handler)
    }

    public func localizationKeys(language: String) -> [String] { locked { strings[language].map { Array($0.keys) } ?? [] } }

    public func localized(_ key: String, language: String) -> String? { locked { strings[language]?[key] } }

    public func theme(_ base: LoomTheme) -> LoomTheme {
        let appearance = locked { self.appearance }
        var theme = base
        if let colors = appearance.colors {
            let overrides = colors.compactMapValues { value -> LoomColor? in
                let hex = value.dropFirst()
                guard value.hasPrefix("#"), hex.count == 6 || hex.count == 8, let rgba = UInt32(hex, radix: 16) else { return nil }
                return hex.count == 6 ? LoomTheme.rgb(rgba) : LoomTheme.rgb(rgba >> 8, CGFloat(rgba & 255) / 255)
            }
            theme.colors.merge(overrides) { _, edited in edited }
        }
        if let fonts = appearance.fonts {
            theme.fontSizes.merge(fonts.mapValues { ($0.size, $0.weight) }) { _, edited in edited }
        }
        return theme
    }

    private func reloadAppearance() {
        let next: Appearance?
        if let themeURL, FileManager.default.fileExists(atPath: themeURL.path) {
            next = (try? Data(contentsOf: themeURL)).flatMap { try? JSONDecoder().decode(Appearance.self, from: $0) }
        } else {
            next = Appearance()
        }
        let nextStrings = readStrings()
        lock.lock()
        let changed = (next.map { appearance != $0 } ?? false) || (nextStrings.map { strings != $0 } ?? false)
        if let next { appearance = next }
        if let nextStrings { strings = nextStrings }
        lock.unlock()
        if changed { revisions.notify(id: appearanceId) }
    }

    private static func canonicalURL(_ url: URL) -> URL {
        #if os(Windows)
        return url.standardizedFileURL.resolvingSymlinksInPath()
        #else
        guard let path = realpath(url.path, nil) else { return url.standardizedFileURL }
        defer { free(path) }
        return URL(fileURLWithPath: String(cString: path))
        #endif
    }

    private func indexSources() {
        var request: [String: Any] = ["root": root.path, "poll": events == nil]
        request["localization"] = tooling.localizationDirectory.map { root.appendingPathComponent($0).path }
        guard let index = try? rules.read([String: String].self, "index", request) else { return }
        locked { paths = index.mapValues { URL(fileURLWithPath: $0) } }
    }

    private func keepPolling() {
        let start = DispatchTime.now()
        schedule("poll", ["registered": registeredIDs, "observed": Array(revisions.observedIDs)])
        let spent = Double(DispatchTime.now().uptimeNanoseconds - start.uptimeNanoseconds) / 1e9
        queue.asyncAfter(deadline: .now() + max(0.1, spent * 20)) { [weak self] in self?.keepPolling() }
    }

    package func compilations(of id: String) -> Int {
        queue.sync { (try? rules.read(Int.self, "compilations", ["id": id])) ?? 0 }
    }

    package func deliver(_ changedPaths: [String], rescan: Bool) {
        queue.async { [weak self] in self?.received(changedPaths, rescan: rescan) }
    }

    private func received(_ changedPaths: [String], rescan: Bool) {
        schedule("watch", ["changes": changedPaths, "rescan": rescan])
    }

    private func schedule(_ action: String, _ fields: [String: Any]) {
        var request = fields
        request["now"] = DispatchTime.now().uptimeNanoseconds
        guard let due = try? rules.read(UInt64.self, action, request), due > 0 else { return }
        pendingFlush?.cancel()
        let flush = DispatchWorkItem { [weak self] in self?.flushPending() }
        pendingFlush = flush
        queue.asyncAfter(deadline: DispatchTime(uptimeNanoseconds: due), execute: flush)
    }

    private func reloadPrelude() {
        let next = readPrelude() ?? bundledPrelude
        lock.lock()
        let changed = currentPrelude != next
        currentPrelude = next
        lock.unlock()
        if changed {
            _ = try? rules.input("prelude", ["bundled": next == bundledPrelude], bytes: Data(next.utf8))
            revisions.notify(id: preludeId)
        }
    }

    private func reloadLibraries() -> Bool {
        guard rules.librariesPath != nil, let next = readLibraries() else { return false }
        lock.lock()
        let changed = currentLibraries.libraries != next.libraries
        if changed {
            librariesAreBundled = next.libraries == bundledLibraries.libraries
            currentLibraries = librariesAreBundled ? bundledLibraries : next
            librariesRevision += 1
        }
        lock.unlock()
        if changed { revisions.notify(id: librariesId) }
        return changed
    }

    private func flushPending() {
        pendingFlush = nil
        guard let change = try? rules.read(LoomLiveRules.Effects.self, "effects", [:]) else { return }
        if change.reloadsPrelude { reloadPrelude() }
        let librariesChanged = change.reloadsLibraries && reloadLibraries()
        if change.reloadsAppearance { reloadAppearance() }
        if change.reloadsMocks { revisions.notify(id: mocksId) }

        let request: [String: Any] = ["root": root.path, "known": Array(Set(registeredIDs).union(revisions.snapshotIDs)),
                                      "librariesChanged": librariesChanged, "observed": Array(revisions.observedIDs)]
        guard let plan = try? rules.read(LoomLiveRules.Plan.self, "plan", request) else { return }
        if let index = plan.index { locked { paths = index.mapValues { URL(fileURLWithPath: $0) } } }
        for id in plan.notifications { revisions.notify(id: id) }
        reload(plan.compile, retryingFailures: plan.retry)
    }

    private func reload(_ ids: Set<String>, retryingFailures: Set<String> = []) {
        guard !ids.isEmpty else { return }
        let prelude = self.prelude
        let (libraries, librariesRevision, compilesInProcess) = locked {
            (currentLibraries, self.librariesRevision, !librariesAreBundled || serviceRefused)
        }
        let observed = revisions.observedIDs
        for id in ids.intersection(observed).sorted() + ids.subtracting(observed).sorted() {
            let bundled = locked { registered[id] }
            let snapshot = revisions.snapshot(for: id)
            guard bundled != nil || snapshot != nil || observed.contains(id) else { continue }
            var fields: [String: Any] = ["root": root.path, "id": id, "retry": retryingFailures.contains(id), "revision": librariesRevision]
            fields["bundled"] = bundled?.path
            guard let input = try? rules.input("prepare", fields), let action = input.first else { continue }
            if action == 1 {
                if snapshot?.hasDocument == true { revisions.publish(id: id, document: nil) }
                continue
            }
            guard let path = sourceURL(for: id), let separator = input.firstIndex(of: 0) else { continue }
            let sourceID = String(decoding: input[1 ..< separator], as: UTF8.self)
            let source = String(decoding: input[(separator + 1)...], as: UTF8.self)
            let modules = LoomModules.fileResolver(root: path.deletingLastPathComponent(), validate: { [rules] file, bytes in
                _ = try rules.input("module", ["path": file.path], bytes: bytes)
            })
            do {
                if action == 3 {
                    let loaded = try? Self.onCompileThread { try LoomCompiler.loadsOnlyModules(source, sourceID: sourceID, resolver: modules) }
                    if try rules.input("bundle", ["loaded": loaded == true]).first == 1 {
                        if snapshot?.hasDocument == true { revisions.publish(id: id, document: nil) }
                        continue
                    }
                }
                let inProcess = {
                    try Self.onCompileThread { try LoomCompilation.inProcess(source, prelude: prelude, libraries: libraries, trust: .app, modules: modules, sourceID: sourceID).document }
                }
                let document: Document
                if let checkoutCompiler {
                    document = try Self.onCompileThread {
                        try self.compileCheckout(checkoutCompiler, source: source, id: sourceID, prelude: prelude, libraries: libraries, revision: librariesRevision, modules: modules)
                    }
                } else if compilesInProcess {
                    document = try inProcess()
                } else {
                    do {
                        document = try Self.onCompileThread { try LoomCompilation.document(source, prelude: prelude, libraries: libraries, trust: .app, modules: modules, sourceID: sourceID) }
                    } catch let failure as LoomCompilation.Failure where failure.transient {
                        locked { serviceRefused = true }
                        NSLog("Loom checkout %@: compiling in-process, the compile service failed: %@", id, failure.message)
                        document = try inProcess()
                    }
                }
                if let bundled, let baseline = baseline(id: id, bundledSource: bundled) {
                    if let problem = LoomScreenResolver.contractViolation(document, against: baseline) { throw LoomOverrideError(problem) }
                    if baseline.meta["sensitive"]?.isTruthy == true, document.meta["sensitive"]?.isTruthy != true {
                        throw LoomOverrideError("the bundled document requires sensitive metadata")
                    }
                }
                _ = try rules.input("finish", ["failed": false])
                revisions.publish(id: id, compiled: document.encoded())
            } catch {
                NSLog("Loom checkout %@: %@", id, String(describing: error))
                _ = try? rules.input("finish", ["failed": true, "transient": (error as? LoomCompilation.Failure)?.transient == true])
            }
        }
    }

    private func baseline(id: String, bundledSource: URL) -> Document? {
        guard let data = try? Data(contentsOf: bundledSource.deletingPathExtension().appendingPathExtension("loomb")) else {
            baselines[id] = nil
            return nil
        }
        if let cached = baselines[id], cached.data == data { return cached.document }
        guard let document = try? Document(data: data, limits: .bundled) else {
            baselines[id] = nil
            return nil
        }
        baselines[id] = Baseline(data: data, document: document)
        return document
    }
}
#endif

