#if DEBUG
import Foundation
import LoomCore
import LoomUI

public final class LoomLiveRegistry {
    public static var shared: LoomLiveRegistry?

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

    public var prelude: String {
        lock.lock()
        defer { lock.unlock() }
        return currentPrelude
    }
    private let bundledLibraries: LoomLibraries
    private var currentLibraries: LoomLibraries
    private var librariesRevision = 0
    private var librariesAreBundled = true
    private var serviceRefused = false
    private let readLibraries: () -> LoomLibraries?

    public var libraries: LoomLibraries {
        lock.lock()
        defer { lock.unlock() }
        return currentLibraries
    }

    public var declarationsChanged: Bool {
        lock.lock()
        defer { lock.unlock() }
        return !librariesAreBundled
    }
    private let queue = DispatchQueue(label: "loom.checkout", qos: .userInitiated)
    private let lock = NSLock()
    private var registered: [String: URL] = [:]
    private var paths: [String: URL] = [:]
    private var previousInputs: [String: Input] = [:]
    private var baselines: [String: Baseline] = [:]
    private var notifiedSources: [String: Data] = [:]
    private var stream: FSEventStreamRef?
    private var polling: DispatchSourceTimer?
    private var polledFiles: [String: FileStamp] = [:]
    private let debounce: TimeInterval
    private let longestDelay: TimeInterval
    private var pendingPaths: Set<String> = []
    private var pendingRescan = false
    private var pendingSince: DispatchTime?
    private var pendingFlush: DispatchWorkItem?
    private var compileCounts: [String: Int] = [:]

    private struct FileStamp: Equatable {
        let inode: UInt64
        let size: Int64
        let seconds: Int
        let nanoseconds: Int

        init?(_ path: String) {
            var info = stat()
            guard stat(path, &info) == 0 else { return nil }
            inode = info.st_ino
            size = info.st_size
            seconds = info.st_mtimespec.tv_sec
            nanoseconds = info.st_mtimespec.tv_nsec
        }
    }
    private static let eventKey = DispatchSpecificKey<EventContext>()

    private final class EventContext {
        weak var registry: LoomLiveRegistry?
    }

    private struct Input {
        let source: Data
        let prelude: String
        let libraries: Int
        let modules: [String: Data]
        let failed: Bool
    }

    private struct Baseline {
        let data: Data
        let document: Document
    }

    private static let compileStackSize = 16 << 20

    private final class CompileOutcome {
        var result: Result<Document, Error>?
    }

    private static func onCompileThread(_ compile: @escaping () throws -> Document) throws -> Document {
        let outcome = CompileOutcome()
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

    private final class ModuleRecorder {
        private let lock = NSLock()
        private var loaded: [String: Data] = [:]

        func record(_ file: URL, _ bytes: Data) {
            lock.lock()
            loaded[file.path] = bytes
            lock.unlock()
        }

        var modules: [String: Data] {
            lock.lock()
            defer { lock.unlock() }
            return loaded
        }
    }

    public init(root: URL, prelude: String, preludePath: String? = nil, preludeFamiliesPath: String? = nil, libraries: LoomLibraries, readPrelude: @escaping () -> String? = { nil },
                librariesPath: String? = nil, readLibraries: @escaping () -> LoomLibraries? = { nil },
                readStrings: @escaping () -> [String: [String: String]]? = { nil }, tooling: LoomHostTooling = LoomHostProfile.current.tooling,
                debounce: TimeInterval = 0.15, longestDelay: TimeInterval = 1) {
        self.root = Self.canonicalURL(root)
        self.tooling = tooling
        self.debounce = debounce
        self.longestDelay = max(debounce, longestDelay)
        self.bundledPrelude = prelude
        self.currentPrelude = prelude
        self.readPrelude = readPrelude
        let canonicalRoot = self.root
        let absolute = { (path: String) in canonicalRoot.appendingPathComponent(path).path }
        self.rules = LoomLiveRules(themePath: tooling.themeOverridePath.map(absolute), preludePath: preludePath.map(absolute),
                                   librariesPath: librariesPath.map(absolute), preludeFamiliesDirectory: preludeFamiliesPath.map { absolute($0) + "/" })
        self.readStrings = readStrings
        self.bundledLibraries = libraries
        self.currentLibraries = libraries
        self.readLibraries = readLibraries

        let eventContext = EventContext()
        eventContext.registry = self
        queue.setSpecific(key: Self.eventKey, value: eventContext)
        let callback: FSEventStreamCallback = { _, _, count, paths, flags, _ in
            let info = DispatchQueue.getSpecific(key: LoomLiveRegistry.eventKey)
            guard let info, let paths = unsafeBitCast(paths, to: CFArray.self) as? [String] else { return }
            let rescan = UnsafeBufferPointer(start: flags, count: count).contains {
                $0 & FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs) != 0
            }
            info.registry?.received(paths, rescan: rescan)
        }
        let directories = tooling.sourceDirectories.map { self.root.appendingPathComponent($0).path }
            .filter { FileManager.default.fileExists(atPath: $0) }
        let flags = kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer
        if !directories.isEmpty,
           let stream = FSEventStreamCreate(nil, callback, nil, directories as CFArray, UInt64(kFSEventStreamEventIdSinceNow), 0.04, FSEventStreamCreateFlags(flags)) {
            FSEventStreamSetDispatchQueue(stream, queue)
            if FSEventStreamStart(stream) {
                self.stream = stream
            } else {
                FSEventStreamInvalidate(stream)
                FSEventStreamRelease(stream)
            }
        }
        queue.async { [weak self] in
            guard let self else { return }
            self.indexSources()
            self.reloadPrelude()
            if self.reloadLibraries() { self.reload(Set(self.registeredIDs).union(self.revisions.snapshotIDs)) }
            for id in self.revisions.observedIDs where id.hasPrefix(self.sourcePrefix) {
                self.revisions.notify(id: id)
            }
            self.reloadAppearance()
            if self.stream == nil { self.startPolling() }
        }
    }

    deinit {
        polling?.cancel()
        if let stream {
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
        }
    }

    public func sourceURL(for id: String) -> URL? {
        lock.lock()
        defer { lock.unlock() }
        return paths[id]
    }

    public func checkoutSource(for id: String) -> String? {
        sourceURL(for: id).flatMap(readSource).map { String(decoding: $0, as: UTF8.self) }
    }

    func observeCompilationInputs(sourceIDs: [String], _ handler: @escaping () -> Void) -> [LoomLiveRevisions.Subscription] {
        ([preludeId, librariesId] + sourceIDs.map { sourcePrefix + $0 }).map { revisions.subscribe(id: $0, handler) }
    }

    public func observeLibraries(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: librariesId, handler)
    }

    public func observeMocks(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: mocksId, handler)
    }

    public var openScreenIDs: [String] {
        revisions.observedIDs.filter { !$0.hasPrefix(".") }.sorted()
    }

    public func mockURL(for id: String) -> URL? {
        guard let source = sourceURL(for: id) else { return nil }
        let stem = source.deletingPathExtension()
        return ["mock.json", "mock.loom"].map { stem.appendingPathExtension($0) }.first { FileManager.default.fileExists(atPath: $0.path) }
    }

    private var registeredIDs: [String] {
        lock.lock()
        defer { lock.unlock() }
        return Array(registered.keys)
    }

    public func register(id: String, bundledSource: URL) {
        lock.lock()
        let wasRegistered = registered[id] != nil
        if !wasRegistered { registered[id] = bundledSource }
        lock.unlock()
        if !wasRegistered {
            queue.async { [weak self] in self?.reload([id]) }
        }
    }

    public var liveAppearance: LoomUIContext.LiveAppearance {
        .init(theme: theme, observe: observeAppearance)
    }

    private func observeAppearance(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: appearanceId, handler)
    }

    public func localizationKeys(language: String) -> [String] {
        lock.lock()
        defer { lock.unlock() }
        return strings[language].map { Array($0.keys) } ?? []
    }

    public func localized(_ key: String, language: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        return strings[language]?[key]
    }

    public func theme(_ base: LoomTheme) -> LoomTheme {
        lock.lock()
        let appearance = appearance
        lock.unlock()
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
            next = try? LoomToolJSON.decode(Appearance.self, file: themeURL)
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
        guard let path = realpath(url.path, nil) else { return url.standardizedFileURL }
        defer { free(path) }
        return URL(fileURLWithPath: String(cString: path))
    }

    private func indexSources() {
        let manager = FileManager.default
        let packages = root.appendingPathComponent("packages")
        let entries = (try? manager.contentsOfDirectory(at: packages, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
        var indexed: [String: URL] = [:]
        var ambiguous = Set<String>()
        for package in entries {
            let sources = package.appendingPathComponent("Sources")
            guard let files = manager.enumerator(at: sources, includingPropertiesForKeys: [.isRegularFileKey], options: [.skipsHiddenFiles]) else { continue }
            for case let file as URL in files where file.pathExtension == "loom" && !file.lastPathComponent.hasSuffix(".test.loom") && !file.lastPathComponent.hasSuffix(".mock.loom") && !rules.isPreludeFamily(file.path) {
                let id = file.deletingPathExtension().lastPathComponent
                if indexed.updateValue(file, forKey: id) != nil { ambiguous.insert(id) }
            }
        }
        for id in ambiguous { indexed[id] = nil }
        lock.lock()
        paths = indexed
        lock.unlock()
    }

    private func startPolling() {
        let directory = tooling.localizationDirectory.map { root.appendingPathComponent($0) }
        let localizations = directory.flatMap { try? FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil) } ?? []
        let families = rules.preludeFamiliesDirectory.map { directory in
            ((try? FileManager.default.contentsOfDirectory(atPath: directory)) ?? []).filter { LoomLiveRules.hasSuffix($0, ".loom") }.sorted().map { directory + $0 }
        } ?? []
        let strings: [String] = localizations.filter { $0.pathExtension == "lproj" }.map { $0.appendingPathComponent("Localizable.strings").path }
        let sharedPaths = [rules.themePath, rules.preludePath].compactMap { $0 } + families + [rules.librariesPath].compactMap { $0 } + strings
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: .milliseconds(80), leeway: .milliseconds(10))
        timer.setEventHandler { [weak self] in self?.poll(sharedPaths: sharedPaths) }
        polling = timer
        timer.resume()
    }

    private func poll(sharedPaths: [String]) {
        let watched = revisions.observedIDs.filter { $0.hasPrefix(sourcePrefix) }.map { String($0.dropFirst(sourcePrefix.count)) }
        lock.lock()
        let sources = Set(registered.keys).union(watched).compactMap { paths[$0] }
        lock.unlock()
        let sourcePaths = sources.flatMap { path -> [String] in
            let id = path.deletingPathExtension().lastPathComponent
            guard let input = previousInputs[id],
                  LoomCompilation.mayImportModules(String(decoding: input.source, as: UTF8.self)) else { return [path.path] }
            let directory = path.deletingLastPathComponent()
            let files = FileManager.default.enumerator(at: directory, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])
            return files?.compactMap { ($0 as? URL).flatMap { $0.pathExtension == "loom" ? $0.path : nil } } ?? [path.path]
        }
        var next: [String: FileStamp] = [:]
        for path in sharedPaths + sourcePaths { next[path] = FileStamp(path) }
        let changes = Set(next.keys).union(polledFiles.keys).filter { next[$0] != polledFiles[$0] }
        polledFiles = next
        if !changes.isEmpty { received(Array(changes), rescan: false) }
    }

    package func compilations(of id: String) -> Int {
        queue.sync { compileCounts[id, default: 0] }
    }

    package func deliver(_ changedPaths: [String], rescan: Bool) {
        queue.async { [weak self] in self?.received(changedPaths, rescan: rescan) }
    }

    private func received(_ changedPaths: [String], rescan: Bool) {
        let relevant = changedPaths.filter(rules.isWatched)
        guard rescan || !relevant.isEmpty else { return }
        pendingPaths.formUnion(relevant)
        pendingRescan = pendingRescan || rescan
        pendingFlush?.cancel()
        let now = DispatchTime.now()
        let first = pendingSince ?? now
        pendingSince = first
        let flush = DispatchWorkItem { [weak self] in self?.flushPending() }
        pendingFlush = flush
        queue.asyncAfter(deadline: min(now + debounce, first + longestDelay), execute: flush)
    }

    private func flushPending() {
        let paths = pendingPaths
        let rescan = pendingRescan
        pendingPaths = []
        pendingRescan = false
        pendingSince = nil
        pendingFlush = nil
        changed(paths, rescan: rescan)
    }

    private func reloadPrelude() {
        let next = readPrelude() ?? bundledPrelude
        lock.lock()
        let changed = currentPrelude != next
        currentPrelude = next
        lock.unlock()
        if changed { revisions.notify(id: preludeId) }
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

    private func changed(_ changedPaths: Set<String>, rescan: Bool) {
        let change = LoomLiveChange(changedPaths, rescan: rescan, rules: rules)
        if change.reloadsPrelude { reloadPrelude() }
        let librariesChanged = change.reloadsLibraries && reloadLibraries()
        if change.reloadsAppearance { reloadAppearance() }
        if change.reloadsMocks { revisions.notify(id: mocksId) }

        lock.lock()
        let registeredIDs = Set(registered.keys)
        let indexed = paths
        lock.unlock()
        let ids = registeredIDs.union(revisions.snapshotIDs)
        if change.needsIndex(Set(indexed.values.map(\.path))) { indexSources() }
        let location = { (id: String) in self.sourceURL(for: id) ?? indexed[id] }
        let sourceIds = change.sourceIDs(location: location)
        let dependents = ids.filter { id in
            guard let input = previousInputs[id], LoomCompilation.mayImportModules(String(decoding: input.source, as: UTF8.self)),
                  let source = location(id) else { return false }
            return change.touchesImports(of: source)
        }
        for id in revisions.observedIDs where id.hasPrefix(sourcePrefix) {
            let sourceId = String(id.dropFirst(sourcePrefix.count))
            guard rescan || sourceIds.contains(sourceId) else { continue }
            let bytes = sourceURL(for: sourceId).flatMap(readSource)
            guard bytes == nil || notifiedSources[sourceId] != bytes else { continue }
            notifiedSources[sourceId] = bytes
            revisions.notify(id: id)
        }
        let next = change.recompiles(known: ids, sourceIDs: sourceIds, dependents: dependents, librariesChanged: librariesChanged)
        reload(next.ids, retryingFailures: next.retryingFailures)
    }

    private func readSource(_ path: URL) -> Data? {
        let file = Self.canonicalURL(path)
        guard file.path.hasPrefix(root.path + "/"),
              let info = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
              info.isRegularFile == true, let bytes = info.fileSize, bytes <= 1_048_576,
              let data = try? Data(contentsOf: file), data.count <= 1_048_576 else { return nil }
        return data
    }

    private func reload(_ ids: Set<String>, retryingFailures: Set<String> = []) {
        guard !ids.isEmpty else { return }
        let prelude = self.prelude
        lock.lock()
        let libraries = currentLibraries
        let librariesRevision = self.librariesRevision
        let compilesInProcess = !librariesAreBundled || serviceRefused
        lock.unlock()
        let observed = revisions.observedIDs
        for id in ids.intersection(observed).sorted() + ids.subtracting(observed).sorted() {
            let path = sourceURL(for: id)
            lock.lock()
            let bundled = registered[id]
            lock.unlock()
            let hasSnapshot = revisions.snapshot(for: id)?.hasDocument == true
            guard let path, FileManager.default.fileExists(atPath: path.path) else {
                previousInputs[id] = nil
                if hasSnapshot { revisions.publish(id: id, document: nil) }
                continue
            }
            guard let data = readSource(path) else { continue }
            if let previous = previousInputs[id], previous.source == data, previous.prelude == prelude, previous.libraries == librariesRevision,
               !(previous.failed && retryingFailures.contains(id)), currentModules(previous.modules) == previous.modules {
                continue
            }
            let source = String(decoding: data, as: UTF8.self)
            let importsModules = LoomCompilation.mayImportModules(source)
            if !importsModules, prelude == bundledPrelude, let bundled, data == (try? Data(contentsOf: bundled)) {
                previousInputs[id] = Input(source: data, prelude: prelude, libraries: librariesRevision, modules: [:], failed: false)
                if hasSnapshot { revisions.publish(id: id, document: nil) }
                continue
            }
            let recorder = ModuleRecorder()
            do {
                compileCounts[id, default: 0] += 1
                let modules = LoomModules.fileResolver(root: path.deletingLastPathComponent(), validate: recorder.record)
                let sourceID = Self.canonicalURL(path).path
                let inProcess = {
                    try Self.onCompileThread { try LoomCompilation.inProcess(source, prelude: prelude, libraries: libraries, trust: .app, modules: modules, sourceID: sourceID).document }
                }
                let document: Document
                if compilesInProcess {
                    document = try inProcess()
                } else {
                    do {
                        document = try Self.onCompileThread { try LoomCompilation.document(source, prelude: prelude, libraries: libraries, trust: .app, modules: modules, sourceID: sourceID) }
                    } catch let failure as LoomCompilation.Failure where failure.transient {
                        lock.lock()
                        serviceRefused = true
                        lock.unlock()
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
                previousInputs[id] = Input(source: data, prelude: prelude, libraries: librariesRevision, modules: recorder.modules, failed: false)
                revisions.publish(id: id, compiled: document.encoded())
            } catch {
                NSLog("Loom checkout %@: %@", id, String(describing: error))
                if let failure = error as? LoomCompilation.Failure, failure.transient {
                    previousInputs[id] = nil
                } else {
                    previousInputs[id] = Input(source: data, prelude: prelude, libraries: librariesRevision, modules: recorder.modules, failed: true)
                }
            }
        }
    }

    private func currentModules(_ recorded: [String: Data]) -> [String: Data] {
        var current: [String: Data] = [:]
        for path in recorded.keys {
            if let bytes = try? Data(contentsOf: URL(fileURLWithPath: path)) { current[path] = bytes }
        }
        return current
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
