import Foundation
import LoomCompiler
import LoomCore
@testable import LoomRenderer
@_spi(LoomDesktop) import LoomTools

typealias Scenario = LoomScenario

extension LoomScenario {
    var rightToLeft: Bool {
        get { direction == "rtl" }
        set { direction = newValue ? "rtl" : "ltr" }
    }

    init(_ file: URL?, name: String?) throws {
        guard let file else {
            if let name { throw Failure("no mock file for scenario \(name)") }
            self.init()
            return
        }
        do {
            let cases = try LoomScenarioFile(desktopFile: file)
            guard name.map(cases.names.contains) ?? true else {
                throw Failure("no scenario \(name ?? "") in \(file.lastPathComponent); available: \(cases.names.joined(separator: ", "))")
            }
            self = try cases.resolve(name)
        } catch let error as LoomToolError {
            throw Failure(error.description)
        }
    }
}
