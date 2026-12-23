import Foundation
import LoomCore
import LoomCoreAnimationCA

final class LoomFlightLanding: LoomFlightLandingEntry {
    let record: LoomFlightRecord
    weak var view: LoomView?
    weak var element: Element?
    let host: LoomPresentationHost

    init(record: LoomFlightRecord, view: LoomView, element: Element, host: LoomPresentationHost) {
        self.record = record
        self.view = view
        self.element = element
        self.host = host
    }
}

public enum LoomFlights {
    public static let ghostPrefix = LoomFlightRecord.ghostPrefix
    public static let didChangeNotification = Notification.Name("LoomFlightsDidChange")
    public static var reduceMotion: () -> Bool = { LoomView.input.reducesMotion }

    static var registry = LoomFlightRegistry<LoomFlightLanding>()
    static var pending: [LoomFlightRecord] { registry.pending }
    static var landings: [LoomFlightLanding] { registry.landings }
    static let concealKey = "loom.flight.conceal"

    public static func isActive(_ id: String, in window: LoomHostWindow?) -> Bool {
        registry.isPending(id, in: window) || registry.isLanding(id, in: window)
    }

    public static func isPending(_ id: String, in window: LoomHostWindow?) -> Bool {
        registry.isPending(id, in: window)
    }

    public static func isLanding(_ id: String, in window: LoomHostWindow?) -> Bool {
        registry.isLanding(id, in: window)
    }

    static func ghost(named name: String) -> LoomPixelImage? {
        registry.snapshot(named: name)
    }

    @discardableResult
    public static func launch(_ launch: LoomFlightLaunch, in window: LoomHostWindow) -> Bool {
        cancel(launch.id, in: window, animated: false)
        guard !reduceMotion(), launch.frame.width > 0, launch.frame.height > 0 else { return false }
        var known: [LoomFlightWeakElement] = []
        if let content = contentView(of: window) {
            for view in loomViews(in: content) where view.runtime.document.hasFlightTargets {
                guard let root = view.runtime.root else { continue }
                known += LoomFlightWeakElement.targets(of: launch.id, in: root)
            }
        }
        let record = registry.launch(launch, in: window, known: known)
        if launch.parks { record.parked = park(launch, in: window) }
        if let source = launch.conceals?.appKitLayer { LoomLayerConceal.hide([source], key: concealKey) }
        changed()
        let expected = record.serial
        DispatchQueue.main.asyncAfter(deadline: .now() + max(0.05, launch.timeout)) {
            guard let current = pending.first(where: { $0.serial == expected }) else { return }
            drop(current, animated: true)
        }
        return true
    }

    public static func cancel(_ id: String, in window: LoomHostWindow?, animated: Bool) {
        for record in pending where record.isFlight(id, in: window) { drop(record, animated: animated) }
        for landing in landings where landing.record.isFlight(id, in: window) { land(landing) }
    }

    static func loomViews(in root: LoomHost) -> [LoomView] {
        var found: [LoomView] = []
        var stack = [root]
        while let view = stack.popLast() {
            if let loom = view as? LoomView { found.append(loom) }
            stack.append(contentsOf: view.childHosts)
        }
        return found
    }

    static func reveal(_ record: LoomFlightRecord) {
        guard let source = registry.revealed(by: record)?.appKitLayer else { return }
        LoomLayerConceal.show([source], key: concealKey)
    }

    static func drop(_ record: LoomFlightRecord, animated: Bool) {
        registry.take(record)
        if let parked = record.parked {
            record.parked = nil
            if animated {
                fadeParked(parked, record.launch.drop) { releaseOverlay(record.window) }
            } else {
                parked.removeFromSuperlayer()
            }
        }
        reveal(record)
        releaseOverlay(record.window)
        changed()
    }

    static func land(_ landing: LoomFlightLanding) {
        guard registry.finish(landing) else { return }
        LoomLayerTransaction.still {
            if let view = landing.view, let element = landing.element {
                view.setFlightPresentation(element, host: nil)
            }
            landing.host.removeFromSuperview()
            reveal(landing.record)
        }
        releaseOverlay(landing.record.window)
        changed()
    }

    static func changed() {
        NotificationCenter.default.post(name: didChangeNotification, object: nil)
    }
}

extension LoomView {
    @discardableResult
    public func launchFlight(_ id: String, snapshot: LoomPixelImage? = nil, snapshotFrame: CGRect? = nil, anchors: [String: CGPoint] = [:],
                             parks: Bool = false, timeout: Double = 1, drop: LoomFlightDrop = .fade, conceals: Bool = false) -> Bool {
        guard let window, let root = runtime.root, let source = LoomFlightLaunch.source(of: id, in: root) else { return false }
        let local = layoutFrame(of: source)
        guard local.width > 0, local.height > 0 else { return false }
        let frame = convert(local, to: nil)
        var image = snapshot
        let layer = (source.renderObject as? LoomHostLayer)?.appKitLayer
        if image == nil, let layer {
            image = LoomView.renderSnapshot([LoomSnapshotLayer(layer, frame: local)], union: local, scale: max(1, renderer.scale))
        }
        let launch = LoomFlightLaunch(id: id, frame: frame, cornerRadius: source.style.cornerRadius, snapshot: image,
                                      snapshotFrame: snapshotFrame.map { convert($0, to: nil) },
                                      anchors: anchors.mapValues { convert($0, to: nil) }, parks: parks, timeout: timeout,
                                      drop: drop, conceals: conceals ? layer : nil)
        return LoomFlights.launch(launch, in: window)
    }

    func setFlightPresentation(_ element: Element, host: LoomPresentationHost?) {
        var hosts: [(element: Element, host: LoomPresentationHost)] = renderer.presentations.values.compactMap { value in
            guard let e = value.element, let h = value.host, e !== element else { return nil }
            return (e, h)
        }
        if let host { hosts.append((element, host)) }
        setPresentationHosts(hosts)
    }

    func flushFlights() {
        guard !flushingFlights, !updating, let window, !LoomFlights.registry.isEmpty else { return }
        flushingFlights = true
        defer { flushingFlights = false }
        followFlights()
        guard runtime.document.hasFlightTargets, let root = runtime.root else { return }
        let records = LoomFlights.pending.filter { $0.window === window }
        guard !records.isEmpty else { return }
        var caught = false
        for record in records {
            let spots = LoomFlightArrival.spots(for: record, in: root, visible: visibleRect, frame: layoutFrame)
            guard !spots.isEmpty else { continue }
            catchFlight(record, at: spots, window: window)
            caught = true
        }
        if caught { update(force: false) }
    }

    private func catchFlight(_ record: LoomFlightRecord, at spots: [LoomFlightArrival.Spot], window: LoomHostWindow) {
        guard let overlay = LoomFlights.overlay(in: window) else { return }
        LoomFlights.registry.take(record)
        let parked = record.parked
        record.parked = nil
        let launch = record.launch
        let arrival = LoomFlightArrival(spots: spots, source: convert(launch.frame, from: nil), snapshot: convert(launch.snapshotFrame ?? launch.frame, from: nil),
                                        anchors: launch.anchors.mapValues { convert($0, from: nil) }, since: LoomTraceClock.uptime())
        LoomLayerTransaction.begin(animated: false)
        parked?.removeFromSuperlayer()
        for (index, spot) in spots.enumerated() {
            let host = LoomFlights.unclippedHost(frame: overlay.convert(convert(spot.frame, to: nil), from: nil))
            overlay.addSubview(host)
            let landing = LoomFlightLanding(record: record, view: self, element: spot.element, host: host)
            LoomFlights.registry.add(landing)
            LoomRowMotion.cancelEntrance(of: spot.element, in: self)
            setFlightPresentation(spot.element, host: host)
            if let handler = spot.element.flightHandler {
                runtime.perform(action: handler.action, on: handler.element, arguments: [.record(arrival.landing(at: index, of: record))])
            }
            if spot.target.standsIn, let snapshot = launch.snapshot {
                standIn(snapshot, inside: spot.element, of: arrival, until: arrival.since + spot.target.hold + launch.timeout)
            }
            let expected = ObjectIdentifier(landing)
            DispatchQueue.main.asyncAfter(deadline: .now() + spot.target.hold) {
                guard let current = LoomFlights.landings.first(where: { ObjectIdentifier($0) == expected }) else { return }
                LoomFlights.land(current)
            }
        }
        LoomLayerTransaction.commit()
        LoomFlights.changed()
    }

    private func followFlights() {
        let mine = LoomFlights.landings.filter { $0.view === self }
        guard !mine.isEmpty else { return }
        for landing in mine {
            guard let element = landing.element, element.rendered, let overlay = landing.host.superview, let window, landing.record.window === window,
                  renderer.presentations[ObjectIdentifier(element)]?.element === element else {
                LoomFlights.land(landing)
                continue
            }
            let original = renderer.presentations[ObjectIdentifier(element)]?.originalFrame(in: renderer.root)
            let frame = original.map { viewRect(fromProjection: $0) } ?? layoutFrame(of: element)
            let target = overlay.convert(convert(frame, to: nil), from: nil)
            guard target != landing.host.frame else { continue }
            LoomLayerTransaction.still { landing.host.frame = target }
        }
    }
}
