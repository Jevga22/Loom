import XCTest
@testable import LoomCompiler
@testable import LoomCore

class KernelScanTestCase: XCTestCase {
    func check(_ kernels: (Kernel, Kernel, [Expr]), _ slots: [Value], locals: [Value] = [.null], _ message: @autoclosure () -> String,
               file: StaticString = #filePath, line: UInt = #line) {
        let (fused, general, program) = kernels
        var steps = 0, expectedSteps = 0
        let got = fused.run(slots, ValueBuffer(locals), nil, program, &steps)
        let expected = general.run(slots, ValueBuffer(locals), nil, program, &expectedSteps)
        XCTAssertTrue(same(got, expected), message(), file: file, line: line)
        XCTAssertEqual(steps, expectedSteps, message(), file: file, line: line)
        guard let got else { return }
        XCTAssertTrue(same(got, VM.eval(program[0], slots: slots, locals: locals, env: nil, program: program)), message(), file: file, line: line)
        var limit = VM.stepLimit - steps
        XCTAssertTrue(same(fused.run(slots, ValueBuffer(locals), nil, program, &limit), got), message(), file: file, line: line)
        XCTAssertEqual(limit, VM.stepLimit, message(), file: file, line: line)
        limit = VM.stepLimit - steps + 1
        XCTAssertNil(fused.run(slots, ValueBuffer(locals), nil, program, &limit), message(), file: file, line: line)
    }

    private func same(_ a: Value?, _ b: Value?) -> Bool {
        switch (a, b) {
        case (nil, nil): return true
        case let (a?, b?): return KConstant.identical(a, b)
        default: return false
        }
    }
}
