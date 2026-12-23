import Foundation
import LoomGeometry
import LoomCore

extension LoomView {
    public var tooltipRegions: [(rect: CGRect, text: String)] {
        zip(tooltipRects, tooltipTags).map { ($0, tooltipOwners[$1]?.description ?? "") }
    }

    func refreshTooltipDocument() {
        tooltipNodes = runtime.document.tooltipNodes
        if !tooltipTags.isEmpty { setTooltips([]) }
    }

    func deferTooltipSync() {
        tooltipSyncDue = ProcessInfo.processInfo.systemUptime + LoomTooltipSyncPlan.debounceInterval
        guard !tooltipSyncScheduled else { return }
        tooltipSyncScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + LoomTooltipSyncPlan.debounceInterval) { [weak self] in self?.fireDeferredTooltipSync() }
    }

    private func fireDeferredTooltipSync() {
        let wait = tooltipSyncDue - ProcessInfo.processInfo.systemUptime
        if LoomTooltipSyncPlan.shouldReschedule(wait: wait) {
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in self?.fireDeferredTooltipSync() }
            return
        }
        tooltipSyncScheduled = false
        if hasTooltips { syncTooltips() }
    }

    func syncTooltips(includingProjection: Bool = false) {
        guard LoomTooltipSyncPlan.shouldSync(includingProjection: includingProjection, hasRenderLayerHost: renderLayerHost != nil, syncScheduled: tooltipSyncScheduled) else { return }
        guard runtime.realizedTooltipCount > 0 else {
            if LoomTooltipSyncPlan.shouldClearTags(realizedTooltipCount: runtime.realizedTooltipCount, hasExistingTags: !tooltipTags.isEmpty) { setTooltips([]) }
            return
        }
        var found: [(CGRect, String)] = []
        collectTooltips(runtime.root, toRoot: .identity, clip: projectedRect(fromView: bounds), into: &found)
        if renderLayerHost != nil {
            found = found.map { (viewRect(fromProjection: $0.0), $0.1) }
        }
        setTooltips(found)
    }

    private func collectTooltips(_ e: Element, toRoot: CGAffineTransform, clip: CGRect, into found: inout [(CGRect, String)]) {
        guard tooltipNodes?.contains(e.node) == true else { return }
        if e.style.hidden || e.style.opacity <= 0 { return }
        if e.kind.isTransparent {
            if let rows = e.lazyRows {
                let pin = e.pinnedRow
                if let span = e.realizedSpan {
                    for index in span {
                        guard let row = rows[index], row !== pin?.row else { continue }
                        collectTooltips(row, toRoot: toRoot, clip: clip, into: &found)
                    }
                }
                if let pin { collectTooltips(pin.row, toRoot: CGAffineTransform(translationX: 0, y: pin.dy).concatenating(toRoot), clip: clip, into: &found) }
                return
            }
            for c in e.children { collectTooltips(c, toRoot: toRoot, clip: clip, into: &found) }
            return
        }
        let shown = LoomView.pose(e).map { $0.concatenating(toRoot) } ?? toRoot
        let frame = e.frame.applying(shown)
        let visible = frame.intersection(clip)
        let onScreen = LoomTooltipSyncPlan.isVisibleOnScreen(isNull: visible.isNull, width: visible.width, height: visible.height)
        guard onScreen || LoomView.escapesFrame(e) else { return }
        let text = e.style.tooltip
        if onScreen, !text.isEmpty { found.append((visible, text)) }
        guard !e.children.isEmpty else { return }
        var inner = CGPoint(x: e.frame.minX, y: e.frame.minY)
        var childClip = clip
        if e.kind.isScroll {
            inner.x -= e.scrollOffset.x
            inner.y -= e.scrollOffset.y
            childClip = visible
        } else if e.style.clip {
            childClip = visible
        }
        let childToRoot = CGAffineTransform(translationX: inner.x, y: inner.y).concatenating(shown)
        for c in e.children { collectTooltips(c, toRoot: childToRoot, clip: childClip, into: &found) }
    }

    private func setTooltips(_ found: [(CGRect, String)]) {
        var prefix = 0
        while prefix < found.count, prefix < tooltipRects.count, found[prefix].0 == tooltipRects[prefix] {
            if let owner = tooltipOwners[tooltipTags[prefix]], !owner.isEqual(to: found[prefix].1) {
                owner.setString(found[prefix].1)
            }
            prefix += 1
        }
        guard LoomTooltipSyncPlan.hasChanges(prefix: prefix, foundCount: found.count, existingCount: tooltipRects.count) else { return }
        for tag in tooltipTags[prefix...] {
            removeToolTip(tag)
            tooltipOwners.removeValue(forKey: tag)
        }
        tooltipTags.removeSubrange(prefix...)
        tooltipRects.removeSubrange(prefix...)
        for (rect, text) in found[prefix...] {
            tooltipRects.append(rect)
            let owner = NSMutableString(string: text)
            let tag = addToolTip(rect, owner: owner, userData: nil)
            tooltipTags.append(tag)
            tooltipOwners[tag] = owner
        }
    }
}
