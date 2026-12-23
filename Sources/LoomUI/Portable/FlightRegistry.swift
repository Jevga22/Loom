import Foundation
import LoomCore

final class LoomFlightRecord {
    static let ghostPrefix = "loom.flight:"

    let serial: Int
    let launch: LoomFlightLaunch
    weak var window: LoomHostWindow?
    var known: [LoomFlightWeakElement]
    var parked: LoomHostLayer?

    init(serial: Int, launch: LoomFlightLaunch, window: LoomHostWindow, known: [LoomFlightWeakElement]) {
        self.serial = serial
        self.launch = launch
        self.window = window
        self.known = known
    }

    var ghost: String { Self.ghostPrefix + String(serial) }

    func isKnown(_ element: Element) -> Bool {
        known.contains { $0.element === element }
    }

    func isFlight(_ id: String, in window: LoomHostWindow?) -> Bool {
        launch.id == id && self.window === window
    }
}

struct LoomFlightWeakElement {
    weak var element: Element?

    static func targets(of id: String, in root: Element) -> [LoomFlightWeakElement] {
        var known: [LoomFlightWeakElement] = []
        root.forEachDescendant { e in
            if e.style.flightTargetId == id { known.append(LoomFlightWeakElement(element: e)) }
        }
        return known
    }
}

protocol LoomFlightLandingEntry: AnyObject {
    var record: LoomFlightRecord { get }
}

struct LoomFlightRegistry<Landing: LoomFlightLandingEntry> {
    private(set) var pending: [LoomFlightRecord] = []
    private(set) var landings: [Landing] = []
    private var serial = 0

    var isEmpty: Bool { pending.isEmpty && landings.isEmpty }

    func isPending(_ id: String, in window: LoomHostWindow?) -> Bool {
        pending.contains { $0.isFlight(id, in: window) }
    }

    func isLanding(_ id: String, in window: LoomHostWindow?) -> Bool {
        landings.contains { $0.record.isFlight(id, in: window) }
    }

    func snapshot(named name: String) -> LoomPixelImage? {
        guard name.hasPrefix(LoomFlightRecord.ghostPrefix), let serial = Int(name.dropFirst(LoomFlightRecord.ghostPrefix.count)) else { return nil }
        return pending.first { $0.serial == serial }?.launch.snapshot ?? landings.first { $0.record.serial == serial }?.record.launch.snapshot
    }

    func usesOverlay(of window: LoomHostWindow) -> Bool {
        pending.contains { $0.window === window && $0.parked != nil } || landings.contains { $0.record.window === window }
    }

    func revealed(by record: LoomFlightRecord) -> LoomHostLayer? {
        guard let source = record.launch.conceals, !pending.contains(where: { $0.launch.conceals === source }),
              !landings.contains(where: { $0.record.launch.conceals === source }) else { return nil }
        return source
    }

    mutating func launch(_ launch: LoomFlightLaunch, in window: LoomHostWindow, known: [LoomFlightWeakElement]) -> LoomFlightRecord {
        serial &+= 1
        let record = LoomFlightRecord(serial: serial, launch: launch, window: window, known: known)
        pending.append(record)
        return record
    }

    mutating func take(_ record: LoomFlightRecord) {
        pending.removeAll { $0 === record }
    }

    mutating func add(_ landing: Landing) {
        landings.append(landing)
    }

    mutating func finish(_ landing: Landing) -> Bool {
        guard let index = landings.firstIndex(where: { $0 === landing }) else { return false }
        landings.remove(at: index)
        return true
    }
}
