import Foundation
import LoomCore
import LoomUI

extension LoomPhysicsPlugin {
    private var letterStats: (Int, Int) {
        guard var reader = view?.runtime.handle?.observe([.string("letterStats")]),
              let sets = reader.count(), let bodies = reader.count() else { return (0, 0) }
        return (sets, bodies)
    }

    public var activeLetterSets: Int { letterStats.0 }

    public var letterBodies: Int { letterStats.1 }
}
