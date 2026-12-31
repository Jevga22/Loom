import Foundation

public struct LoomHostRules {
    public var rowPadding: CGFloat = 0.25
    public var rowKeep: CGFloat?
    public var buildsRowsAheadLater = false
    public var rigidRows = false
    public var suppressesRowMotion = false
    public var fadesOffscreenMoves = false
    public var moveBackdrop: String?
    public var fractionalFrameIDs: Set<String> = []

    public init() {}
}

package struct LoomNotedListMoves {
    private struct Noted {
        let row: LoomLazyRowMove
        let place: (move: LoomListMove, scroll: Element)?
        let isDrawn: Bool
    }

    private struct Key: Hashable {
        let list: ObjectIdentifier
        let row: Value
    }

    private var noted: [Noted] = []
    private var known: Set<Key> = []

    package init() {}

    package mutating func note(_ moves: [LoomLazyRowMove], isDrawn: (Element) -> Bool = { _ in true }) {
        for move in moves where known.insert(Key(list: ObjectIdentifier(move.list), row: move.key)).inserted {
            let place = move.list.verticalListPlace.map { (move: LoomListMove(move, in: $0.scroll, top: $0.top), scroll: $0.scroll) }
            noted.append(Noted(row: move, place: place, isDrawn: move.row.map(isDrawn) ?? false))
        }
    }

    private func crossfade(_ entry: Noted, in runtime: LoomRustSession, whenSeenThroughout: Bool) -> LoomListRowCrossfade? {
        let rows = entry.row.list
        guard let (move, old) = entry.place, let (scroll, top) = rows.verticalListPlace, scroll === old,
              let index = runtime.lazyIndex(of: move.key, in: rows, hint: move.oldRow?.locals.last?.asInt),
              let travel = move.travel(to: index, in: scroll, top: top), travel.crossfades(whenSeenThroughout: whenSeenThroughout) else { return nil }
        return LoomListRowCrossfade(outgoing: move.oldRow, incoming: travel.endsOnScreen ? rows.lazyRows?[index] : nil,
                                    visibleOrigin: travel.startsOnScreen, scrollShift: scroll.scrollOffset.y - move.oldScrollOffset)
    }

    package func crossfades(in runtime: LoomRustSession, whenSeenThroughout: Bool) -> [LoomListRowCrossfade] {
        noted.compactMap { crossfade($0, in: runtime, whenSeenThroughout: whenSeenThroughout) }
    }

    package func entrances(in runtime: LoomRustSession) -> [(row: Element, shift: CGFloat)] {
        noted.compactMap { entry in
            let rows = entry.row.list
            guard !entry.isDrawn, let move = entry.place?.move, let (scroll, top) = rows.verticalListPlace,
                  let row = rows.children.first(where: { runtime.rowKey(of: $0) == move.key }), let index = row.locals.last?.asInt,
                  move.travel(to: index, in: scroll, top: top)?.endsOnScreen == true else { return nil }
            let y = top + rows.rowOffsets[index] - scroll.scrollOffset.y
            return (row, min(max(-rows.rowHeightList[index], move.oldY), scroll.frame.height) - y)
        }
    }
}
