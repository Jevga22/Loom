import LoomCore
import XCTest
@testable import LoomCompiler

final class ModuleDuplicateNameTests: XCTestCase {
    private func compileError(_ source: String, module: String = "component Label(text) { Text(text) }") -> CompileError? {
        do {
            _ = try LoomCompiler.compile(source, modules: { path, _ in LoomModuleSource(id: path, text: module) })
            return nil
        } catch let error as CompileError {
            return error
        } catch {
            return CompileError(message: "\(error)", line: 0, column: 0)
        }
    }

    func testAnImportDoesNotForbidAStateAndAFunctionWithOneName() {
        let document = """
        state total = 2
        func total(items) = count(items)
        Text("\\(total) \\(total([1]))")
        """
        XCTAssertNil(compileError(document))
        XCTAssertNil(compileError("import \"./shared.loom\"\n" + document))
    }
}
