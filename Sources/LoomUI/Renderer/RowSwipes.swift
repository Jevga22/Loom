import CLoomHost
import Foundation
import LoomCore

final class SwipeIcon {
    let name: String
    let picture = loom_image_create()
    let size: CGSize, offset: CGFloat, isFlipped: Bool
    private let play: (Bool) -> Void
    private(set) var isPlaying = false

    init(_ id: String, size: CGSize, offset: CGFloat, isFlipped: Bool, play: @escaping (Bool) -> Void) {
        (name, self.size, self.offset, self.isFlipped, self.play) = ("swipe:\(picture):" + id, size, offset, isFlipped, play)
    }

    deinit { loom_image_close(picture) }

    func setPlaying(_ playing: Bool) {
        guard isPlaying != playing else { return }
        isPlaying = playing
        play(playing)
    }
}

final class RowSwipe {
    let instance: Int, id: String
    let icons: [SwipeIcon?]
    fileprivate(set) var isOpen = false

    init(_ row: LoomRustSwipe, icons: [SwipeIcon?]) { (instance, id, self.icons) = (row.instance, row.name, icons) }

    func play(_ playing: [Int]) { icons.enumerated().forEach { $1?.setPlaying(playing.contains($0)) } }
}

final class RowSwipes {
    private struct WheelStart {
        private var last: Double?
        private(set) var isFirst = true

        mutating func note(at time: Double, within timeout: Double) {
            isFirst = last.map { time < $0 || time - $0 > timeout } ?? true
            last = time
        }

        mutating func end() { (last, isFirst) = (nil, true) }
    }

    private let clock: Clock
    var perform: (Int32, Element, [Value]) -> Void = { _, _, _ in }
    var closeRows: (() -> Bool)?
    var element: (Int) -> Element? = { _ in nil }
    var reducesMotion: () -> Bool = { false }
    var allows: ((CGFloat) -> Bool)?
    var needsHorizontalStart = false
    var isInverted: () -> Bool = { true }
    private var start = WheelStart()
    var makeIcon: ((String, LoomColor, CGFloat) -> SwipeIcon?)?
    var onChange: ((String?) -> Void)?
    private var shownId: String?
    private(set) var open: RowSwipe?
    private var closing: [RowSwipe] = []
    private var held: LoomRustSwipe.Held?
    private var view: (element: Element, distance: CGFloat)?

    init(clock: Clock) { self.clock = clock }

    var tracks: Bool { held != nil || view != nil }
    var tracksRow: Bool { held == .row }
    var tracksReveal: Bool { tracksRow || held == .drag }
    private var shown: [RowSwipe] { (open.map { [$0] } ?? []) + closing }
    var elements: [Element] { shown.compactMap { element($0.instance) } }
    var isEmpty: Bool { open == nil && closing.isEmpty }

    func noteWheel(within timeout: Double) { start.note(at: clock.now, within: timeout) }
    func endWheel() { start.end() }
    func mayBeginRow(dx: Double, dy: Double) -> Bool { !needsHorizontalStart || start.isFirst && dy == 0 && dx != 0 }

    private func noteChange() {
        let id = (open ?? closing.last)?.id
        guard id != shownId else { return }
        shownId = id
        onChange?(id)
    }

    func picture(named name: String) -> UInt32? {
        guard name.hasPrefix("swipe:") else { return nil }
        return shown.lazy.flatMap(\.icons).compactMap { $0 }.first { $0.name == name }?.picture
    }

    func holds(_ e: Element) -> Bool { !isEmpty && elements.contains { e === $0 || e.isDescendant(of: $0) } }

    func beginView(_ e: Element, by dx: CGFloat) { view = (e, dx) }
    func move(by dx: CGFloat) { view?.distance += dx }

    func lift(cancelled: Bool = false) {
        held = nil
        guard let (e, moved) = view else { return }
        view = nil
        guard !cancelled, let hit = LoomViewSwipe.triggered(e, dx: moved) else { return }
        perform(hit.action, e, [.int(hit.direction)])
    }

    @discardableResult
    func close() -> Bool {
        lift(cancelled: true)
        return closeRows?() == true
    }
}

#if LOOM_PORTABLE
extension RowSwipes {
    func refusals(dx: Double, dy: Double, precise: Bool) -> (late: Bool, leading: Bool, trailing: Bool) {
        guard precise, abs(dx) > abs(dy), !tracks else { return (false, false, false) }
        return (!mayBeginRow(dx: dx, dy: dy), allows?(1) == false, allows?(-1) == false)
    }

    func take(_ rows: [LoomRustSwipe], held: LoomRustSwipe.Held?) -> [Value]? {
        let old = shown
        var icons: [Value]?
        (self.held, open, closing) = (held, nil, [])
        for row in rows {
            let known = row.asks.isEmpty ? old.first { $0.instance == row.instance } : nil
            let swipe = known ?? RowSwipe(row, icons: row.asks.map { makeIcon?($0.id, $0.color, $0.iconSide) })
            if !row.asks.isEmpty {
                icons = swipe.icons.map { icon in
                    icon.map { .list([.string($0.name), .double(Double($0.size.width)), .double(Double($0.size.height)), .double(Double($0.offset)), .bool($0.isFlipped)]) } ?? .null
                }
            }
            swipe.isOpen = row.isOpen
            swipe.play(row.plays)
            if row.isActive { open = swipe } else { closing.append(swipe) }
        }
        for swipe in old where !shown.contains(where: { $0 === swipe }) { swipe.play([]) }
        noteChange()
        return icons
    }
}
#endif
