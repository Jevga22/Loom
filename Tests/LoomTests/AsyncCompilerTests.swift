import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class AsyncCompilerTests: XCTestCase {
    private func testLibraries() -> LoomLibraries {
        let api = LoomLibrary(name: "api", summary: "Test async API.", functions: [
            LoomFunction("fetch", ["id"], kind: .async, access: .public, summary: "Fetch by id."),
            LoomFunction("send", ["amount"], kind: .async, access: .user, summary: "Send amount."),
            LoomFunction("secret", [], kind: .async, access: .app, summary: "App-only async."),
            LoomFunction("ping", [], kind: .action, access: .public, summary: "Sync action."),
            LoomFunction("calc", ["x"], kind: .pure, access: .public, summary: "Pure query."),
            LoomFunction("confirm", ["event", "title", "text"], kind: .action, access: .user, summary: "Legacy event confirm."),
            LoomFunction("confirm", ["title", "text"], kind: .async, access: .user, summary: "Async confirm."),
        ])
        let libs = LoomLibraries.standard.merged(with: LoomLibraries([api]))
        return libs
    }

    private func compile(_ source: String, trust: LoomTrust = .app) throws -> Document {
        try LoomCompiler.compile(source, libraries: testLibraries(), trust: trust)
    }

    private func allOps(in doc: Document) -> [ActionOp] {
        var out: [ActionOp] = []
        func collect(_ ops: [ActionOp]) {
            for op in ops {
                out.append(op)
                switch op {
                case let .animate(_, inner): collect(inner)
                case let .ifElse(_, t, o): collect(t); collect(o)
                default: break
                }
            }
        }
        for a in doc.actions { collect(a.ops) }
        return out
    }

    func testBasicAwaitAndTimeoutCodegenAndRoundTrip() throws {
        let doc = try compile("""
        import api
        state status = ""
        Button("Go") {
            let ok = await api.confirm("Title", "Body")
            if ok {
                let r = await(timeout: 15) api.send(42)
                status = r.ok ? "sent" : r.error
            }
        }
        """)
        let data = doc.encoded()
        XCTAssertEqual(data[4], 7)
        let decoded = try Document(data: data)
        XCTAssertEqual(decoded, doc)
        XCTAssertEqual(decoded.encoded(), data)

        let awaits = allOps(in: doc).compactMap { op -> (Int32, Int, Int32, Int32, Int32)? in
            if case let .awaitHost(f, args, timeout, res, resume, _, _) = op {
                return (f, args.count, timeout, res, resume)
            }
            return nil
        }
        XCTAssertEqual(awaits.count, 2)
        XCTAssertEqual(doc.functions[Int(awaits[0].0)], "api.confirm")
        XCTAssertEqual(awaits[0].1, 2)
        XCTAssertEqual(awaits[0].2, -1)
        XCTAssertGreaterThanOrEqual(awaits[0].3, 0)
        XCTAssertGreaterThanOrEqual(awaits[0].4, 0)

        XCTAssertEqual(doc.functions[Int(awaits[1].0)], "api.send")
        XCTAssertEqual(awaits[1].1, 1)
        XCTAssertGreaterThanOrEqual(awaits[1].2, 0)
        XCTAssertGreaterThanOrEqual(awaits[1].3, 0)
        XCTAssertGreaterThanOrEqual(awaits[1].4, 0)
    }

    func testAwaitWithOrWithoutResultKeepsResumeTimeoutAndCatch() throws {
        for call in ["api.fetch(1)", "all(api.fetch(1), api.fetch(2))", "race(api.fetch(1), api.fetch(2))"] {
            for binding in ["", "let value = "] {
                let doc = try compile("import api\non load { try { \(binding)await(timeout: 4) \(call); emit(\"done\") } catch { emit(\"failed\") } }\nText(\"\")")
                let awaits = allOps(in: try Document(data: doc.encoded())).compactMap { op -> (Int32, Int32, Int32, Int32)? in
                    switch op {
                    case let .awaitHost(_, _, timeout, result, resume, _, onError), let .awaitGroup(_, _, timeout, result, resume, _, onError):
                        return (timeout, result, resume, onError)
                    default: return nil
                    }
                }
                XCTAssertEqual(awaits.count, 1)
                let (timeout, result, resume, onError) = try XCTUnwrap(awaits.first)
                XCTAssertEqual(result >= 0, !binding.isEmpty)
                XCTAssertGreaterThanOrEqual(timeout, 0)
                XCTAssertGreaterThanOrEqual(resume, 0)
                XCTAssertGreaterThanOrEqual(onError, 0)
            }
        }
    }

    func testDualKindOverloadsCoexist() throws {
        let doc = try compile("""
        import api
        state status = ""
        on confirmed(ok) {
            status = ok ? "legacy" : "no"
        }
        VStack {
            Button("Legacy") {
                api.confirm("confirmed", "T", "B")
            }
            Button("Async") {
                let ok = await api.confirm("T", "B")
                status = ok ? "async" : "no"
            }
        }
        """)
        let ops = allOps(in: doc)
        XCTAssertTrue(ops.contains { if case .host = $0 { return true }; return false })
        XCTAssertTrue(ops.contains { if case .awaitHost = $0 { return true }; return false })
        let decoded = try Document(data: doc.encoded())
        XCTAssertEqual(decoded, doc)
    }

    func testSyncDocumentKeepsFormatVersionFour() throws {
        let doc = try compile("""
        import api
        state n = 0
        Button("Tap") {
            n += 1
            api.ping()
        }
        """)
        let data = doc.encoded()
        XCTAssertEqual(data[4], 4)
        XCTAssertFalse(doc.actions.contains { $0.isAsync || $0.usesV7 })
        XCTAssertEqual(try Document(data: data), doc)
    }

    func testLocalsPreservedAcrossAwaitsUseSetLocalNotBind() throws {
        let doc = try compile("""
        import api
        state out = ""
        Button("Go") {
            let prefix = "hi:"
            var acc = 1
            let a = await api.fetch(1)
            acc += a
            let b = await api.fetch(acc)
            out = prefix + str(acc + b)
        }
        """)
        let ops = allOps(in: doc)
        XCTAssertFalse(ops.contains { if case .bind = $0 { return true }; return false })
        let setLocals = ops.compactMap { op -> Int32? in
            if case let .setLocal(idx, _) = op { return idx }
            return nil
        }
        XCTAssertTrue(setLocals.contains(0))
        XCTAssertTrue(setLocals.contains(1))
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
    }

    func testAwaitInsideIfForAndNestedBlocks() throws {
        let doc = try compile("""
        import api
        state items = [1, 2, 3]
        state total = 0
        Button("Run") {
            for x, i in items {
                if x > 1 {
                    let v = await api.fetch(x + i)
                    for y in [10, 20] {
                        let w = await api.fetch(v + y)
                        total += w
                    }
                } else {
                    total += 1
                }
            }
        }
        """)
        let ops = allOps(in: doc)
        let awaitCount = ops.filter { if case .awaitHost = $0 { return true }; return false }.count
        let jumpCount = ops.filter { if case .jump = $0 { return true }; return false }.count
        XCTAssertEqual(awaitCount, 2)
        XCTAssertGreaterThanOrEqual(jumpCount, 4)
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
    }

    func testTryCatchAndNestedTryCatch() throws {
        let doc = try compile("""
        import api
        state status = ""
        Button("Run") {
            try {
                let a = await api.fetch(1)
                try {
                    let b = await api.fetch(a)
                    status = str(b)
                } catch innerErr {
                    let fallback = await api.fetch(99)
                    status = "inner:" + str(innerErr) + ":" + str(fallback)
                }
            } catch outerErr {
                status = "outer:" + str(outerErr)
            }
        }
        """)
        let awaits = allOps(in: doc).compactMap { op -> (Int32, Int32, Int32)? in
            if case let .awaitHost(_, args, _, _, _, catchLocal, onError) = op {
                return (args.first ?? -1, catchLocal, onError)
            }
            return nil
        }
        XCTAssertEqual(awaits.count, 3)
        XCTAssertTrue(awaits.allSatisfy { $0.1 >= 0 && $0.2 >= 0 })
        let distinctCatchTargets = Set(awaits.map { $0.2 })
        XCTAssertEqual(distinctCatchTargets.count, 2)
        let fetchOneCatch = awaits.first { doc.exprs[Int($0.0)].code == [.push(.int(1))] }?.2
        let fetchFallbackCatch = awaits.first { doc.exprs[Int($0.0)].code == [.push(.int(99))] }?.2
        let fetchInnerCatch = awaits.first { doc.exprs[Int($0.0)].code != [.push(.int(1))] && doc.exprs[Int($0.0)].code != [.push(.int(99))] }?.2
        XCTAssertNotNil(fetchOneCatch)
        XCTAssertEqual(fetchOneCatch, fetchFallbackCatch)
        XCTAssertNotEqual(fetchOneCatch, fetchInnerCatch)
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
    }

    func testUnnamedCatchAndWithAnimationAndExclusive() throws {
        let doc = try compile("""
        import api
        state n = 0
        exclusive on refresh(x) {
            withAnimation(0.3) {
                try {
                    n = await api.fetch(x)
                } catch {
                    n = -1
                }
            }
        }
        VStack {
            Button("A", exclusive: true) {
                await api.fetch(1)
            }
            Text("B").onTap(exclusive: true) {
                await api.fetch(2)
            }
            Text("C").reveal(trailing: "Del", exclusive: true) {
                await api.fetch(3)
            }
            for x in [1, 2] {
                Text("\\(x)")
            }.onMove(exclusive: true) {
                await api.fetch(from)
            }
        }
        """)
        let exclusiveCount = doc.actions.filter(\.exclusive).count
        XCTAssertEqual(exclusiveCount, 5)
        let animActions = doc.actions.filter { a in
            a.ops.contains { if case .animate(300, _) = $0 { return true }; return false }
        }
        XCTAssertGreaterThanOrEqual(animActions.count, 2)
        let decoded = try Document(data: doc.encoded())
        XCTAssertEqual(decoded, doc)
        XCTAssertEqual(decoded.actions.filter(\.exclusive).count, 5)
    }

    func testActionFunctionsAndPureFunctionsCoexist() throws {
        let doc = try compile("""
        import api
        import format
        state result = ""
        func double(x) = x * 2
        func clamped(x) { return min(x, 10) }
        func formatted(x) { format.number(x) }
        func bump(x) {
            result = formatted(clamped(double(x)))
        }
        async func loadPair(a, b) {
            let x = await api.fetch(a)
            if x == nil {
                return "empty"
            }
            let y = await api.fetch(b)
            return str(x) + "+" + str(y)
        }
        VStack {
            Text(formatted(clamped(double(3))))
            Button("Go") {
                bump(4)
                let pair = await loadPair(1, 2)
                result = pair
            }
        }
        """)
        let awaits = allOps(in: doc).filter { if case .awaitHost = $0 { return true }; return false }
        XCTAssertEqual(awaits.count, 2)
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
    }

    func testTerminalHelperParameterInitializationRequiresV7() throws {
        let compiled = try compile("""
        state result = 0
        func save(value) { result = value }
        on go() { save(42) }
        Text("ok")
        """)
        let data = compiled.encoded()
        XCTAssertEqual(data[4], 7)
        let decoded = try Document(data: data)
        let runtime = LoomTestPage(document: decoded)
        XCTAssertTrue(runtime.handle("go"))
        XCTAssertEqual(runtime.value(of: "result"), .int(42))
    }

    func testFunctionUsesDistinguishOverloadsAndTrackEdits() throws {
        var doc = try compile("""
        import api
        on confirmed(ok) { api.ping() }
        on go() {
            if true {
                api.confirm("confirmed", "T", "B")
                let ok = await api.confirm("T", "B")
            }
        }
        Text("test")
        """)
        let uses = try XCTUnwrap(doc.functionUses)
        XCTAssertEqual(Set(uses.filter { $0.0 == "api.confirm" }.compactMap { $0.1 }), [.async, .action])
        let libs = testLibraries()
        XCTAssertNil(libs.violation(doc, trust: .user))
        doc.functions.append("api.secret")
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("api.secret needs app access"))
        doc.functions.removeLast()
        let index = try XCTUnwrap(doc.functions.firstIndex(of: "api.confirm"))
        doc.functions[index] = "api.secret"
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("api.secret"))
    }

    func testDocumentCachesAsyncFlagAcrossActionEditsAndDecode() throws {
        let libs = testLibraries()
        var doc = try compile("""
        import api
        on go() { api.ping() }
        Text("ok")
        """)
        XCTAssertEqual(Mirror(reflecting: doc).descendant("hasAsyncActions") as? Bool, false)
        XCTAssertTrue(libs.resolve(doc, trust: .user).asyncAllowed.isEmpty)
        let sync = doc
        let index = Int(try XCTUnwrap(doc.handlers.first?.action))
        doc.actions[index].ops = [.awaitHost(function: 0, args: [], timeout: -1, resultLocal: -1, resume: -1, catchLocal: -1, onError: -1)]
        doc.functions[0] = "api.secret"
        XCTAssertTrue(doc.hasAsyncActions)
        XCTAssertFalse(sync.hasAsyncActions)
        XCTAssertEqual(libs.resolve(doc, trust: .user).asyncAllowed, [false])
        XCTAssertTrue(try Document(data: doc.encoded()).hasAsyncActions)
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("needs app access"))
        doc.actions[index] = Action(ops: [])
        XCTAssertFalse(doc.hasAsyncActions)
        doc.actions[index].exclusive = true
        XCTAssertTrue(doc.hasAsyncActions)
        doc.actions.removeAll()
        XCTAssertFalse(doc.hasAsyncActions)
    }

    func testShortCircuitAwaitLowersToBranches() throws {
        let doc = try compile("""
        import api
        state cond = false
        state out = nil
        Button("Go") {
            let a = cond && await api.fetch(1)
            let b = cond || await api.fetch(2)
            let c = out ?? await api.fetch(3)
            let d = cond ? await api.fetch(4) : await api.fetch(5)
            out = [a, b, c, d]
        }
        """)
        let ops = allOps(in: doc)
        let ifCount = ops.filter { if case .ifElse = $0 { return true }; return false }.count
        let awaitCount = ops.filter { if case .awaitHost = $0 { return true }; return false }.count
        XCTAssertEqual(ifCount, 4)
        XCTAssertEqual(awaitCount, 5)
        XCTAssertEqual(try Document(data: doc.encoded()), doc)
    }

    func testBinaryDecoderRejectsMalformedV7Payloads() throws {
        let doc = try compile("""
        import api
        state n = 0
        Button("Go", exclusive: true) {
            n = await api.fetch(1)
        }
        """)
        let valid = doc.encoded()
        XCTAssertEqual(valid[4], 7)

        var downgraded = valid
        downgraded[4] = 6
        XCTAssertThrowsError(try Document(data: downgraded))

        let badJump = Document(
            title: "",
            state: [],
            exprs: [],
            actions: [Action(ops: [.jump(action: 5)])],
            nodes: [Node(kind: .text)],
            root: 0
        )
        XCTAssertThrowsError(try Document(data: badJump.encoded()))

        let badAwaitResume = Document(
            title: "",
            state: [],
            exprs: [],
            actions: [Action(ops: [.awaitHost(function: 0, args: [], timeout: -1, resultLocal: -1, resume: 9, catchLocal: -1, onError: -1)])],
            nodes: [Node(kind: .text)],
            root: 0,
            functions: ["api.fetch"]
        )
        XCTAssertThrowsError(try Document(data: badAwaitResume.encoded()))

        let badAwaitError = Document(
            title: "",
            state: [],
            exprs: [],
            actions: [Action(ops: [.awaitHost(function: 0, args: [], timeout: -1, resultLocal: -1, resume: -1, catchLocal: -1, onError: 9)])],
            nodes: [Node(kind: .text)],
            root: 0,
            functions: ["api.fetch"]
        )
        XCTAssertThrowsError(try Document(data: badAwaitError.encoded()))

        let badLocal = Document(
            title: "",
            state: [],
            exprs: [],
            actions: [Action(ops: [.awaitHost(function: 0, args: [], timeout: -1, resultLocal: 300, resume: -1, catchLocal: -1, onError: -1)])],
            nodes: [Node(kind: .text)],
            root: 0,
            functions: ["api.fetch"]
        )
        XCTAssertThrowsError(try Document(data: badLocal.encoded()))
    }
}
