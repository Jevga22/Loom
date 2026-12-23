import AppKit
import LoomCore

extension TextBox {
    static func clusterEnds(in line: CTLine) -> [Int: Int] {
        var result: [Int: Int] = [:]
        for run in CTLineGetGlyphRuns(line) as? [CTRun] ?? [] {
            let count = CTRunGetGlyphCount(run)
            guard count > 0 else { continue }
            var indices = [CFIndex](repeating: 0, count: count)
            CTRunGetStringIndices(run, CFRange(location: 0, length: count), &indices)
            let range = CTRunGetStringRange(run)
            let boundaries = Array(Set(indices + [range.location + range.length])).sorted()
            for (start, end) in zip(boundaries, boundaries.dropFirst()) { result[start] = end }
        }
        return result
    }

    func forEachFindGlyph(revealed: Bool, color: CGColor, budget: inout Int, _ visit: (LoomFindGlyph) -> Void) {
        var truncatedClusterEnds: [Int: Int] = [:]
        if let source = truncationSource {
            let count = CTLineGetGlyphCount(source)
            guard count <= budget else { budget = -1; return }
            budget -= count
            truncatedClusterEnds = Self.clusterEnds(in: source)
        }
        let length = string.length
        var excluded = IndexSet()
        for range in emojis.map(\.range) + images.map(\.range) + (revealed ? [] : spoilers) {
            let clipped = NSIntersectionRange(range, NSRange(location: 0, length: length))
            if clipped.length > 0 { excluded.insert(integersIn: clipped.location..<NSMaxRange(clipped)) }
        }
        let hasExclusions = !excluded.isEmpty
        for (lineIndex, line) in lines.enumerated() {
            guard origins.indices.contains(lineIndex) else { continue }
            let origin = origins[lineIndex]
            for run in CTLineGetGlyphRuns(line) as? [CTRun] ?? [] {
                let count = CTRunGetGlyphCount(run)
                guard count > 0 else { continue }
                guard count <= budget else { budget = -1; return }
                budget -= count
                let attributes = CTRunGetAttributes(run) as NSDictionary
                guard attributes[LoomCoreTextBackend.truncationTokenKey.rawValue as NSString] == nil, (runInk(attributes) ?? color).alpha > 0 else { continue }
                var indices = [CFIndex](repeating: 0, count: count)
                var positions = [CGPoint](repeating: .zero, count: count)
                var advances = [CGSize](repeating: .zero, count: count)
                CTRunGetStringIndices(run, CFRange(location: 0, length: count), &indices)
                CTRunGetPositions(run, CFRange(location: 0, length: count), &positions)
                CTRunGetAdvances(run, CFRange(location: 0, length: count), &advances)
                let runRange = CTRunGetStringRange(run)
                let runEnd = runRange.location + runRange.length
                let ordered = indices[0] >= runRange.location && indices[count - 1] < runEnd
                    && (1..<count).allSatisfy { indices[$0 - 1] < indices[$0] }
                var ends: [Int: Int] = [:]
                if !ordered {
                    let boundaries = Array(Set(indices + [runEnd])).sorted()
                    ends = Dictionary(uniqueKeysWithValues: zip(boundaries, boundaries.dropFirst()))
                }
                var ascent: CGFloat = 0, descent: CGFloat = 0
                CTRunGetTypographicBounds(run, CFRange(location: 0, length: count), &ascent, &descent, nil)
                for i in indices.indices {
                    let start = indices[i]
                    let localEnd = ordered ? (i + 1 < count ? indices[i + 1] : runEnd) : ends[start]
                    guard let end = truncatedClusterEnds[start] ?? localEnd, start >= 0, end > start, end <= length,
                          !hasExclusions || !excluded.intersects(integersIn: start..<end) else { continue }
                    let range = NSRange(location: start, length: end - start)
                    let isReplacement = range.length == 1
                        ? string.character(at: start) == 0xfffc
                        : string.range(of: "\u{fffc}", range: range).location != NSNotFound
                    guard !isReplacement else { continue }
                    let x = positions[i].x, advance = advances[i].width
                    let rect = CGRect(x: origin.x + min(x, x + advance), y: origin.y - positions[i].y - ascent, width: abs(advance), height: ascent + descent)
                    guard rect.minX.isFinite, rect.minY.isFinite, rect.width.isFinite, rect.height.isFinite, rect.height > 0 else { continue }
                    visit(LoomFindGlyph(range: range, rect: rect, line: lineIndex))
                }
            }
        }
    }
}

final class LoomRenderedTextState {
    struct Entry: FindEntry {
        weak var element: Element?
        weak var layer: CALayer?
        weak var box: TextBox?
        let sourceRange: NSRange
        let glyphs: LoomFindGlyphGroup
        let flatGeneration: Int?
        let revealed: Bool
    }

    var registry = FindRegistry<Entry>()
    var overlays: [CAShapeLayer] = []
    var generation: UUID { registry.generation }
    var entries: [Entry] { registry.entries }

    func clearHighlights() {
        for overlay in overlays { overlay.removeFromSuperlayer() }
        overlays.removeAll()
    }

    func invalidate() {
        registry.invalidate()
        clearHighlights()
    }
}

extension LoomView {
    public func renderedTextSnapshot(maximumGlyphs: Int = 262_144) -> LoomRenderedTextSnapshot {
        precondition(Thread.isMainThread)
        let state = renderedTextState ?? LoomRenderedTextState()
        renderedTextState = state
        state.invalidate()
        var budget = min(max(0, maximumGlyphs), 1_048_576)
        guard !hasPendingUpdate else {
            return LoomRenderedTextSnapshot(generation: state.generation, segments: [], omissions: [.pendingUpdate])
        }
        return Self.collectRenderedText(runtime.root, rootLayer: layer, state: state, budget: &budget, hidden: isHiddenOrHasHiddenAncestor, theme: theme)
    }

    static func collectRenderedText(_ root: Element, rootLayer: CALayer?, state: LoomRenderedTextState, budget: inout Int, hidden: Bool, theme: LoomTheme) -> LoomRenderedTextSnapshot {
        var segments: [LoomRenderedTextSegment] = []
        var omissions: Set<LoomRenderedTextSnapshot.Omission> = []
        func read(_ element: Element, flat: FlatLayer?, offset: CGPoint) {
            let box = element.textLayout as? TextBox
            guard box != nil || element.textLayout == nil else { return }
            let textLayer = element.renderObject as? TextLayer
            let layer: CALayer? = textLayer ?? flat
            let painted = flat?.displayedGeneration == flat?.generation && flat?.paintedContents != nil
            let facts = FindTextFacts(isLaidOut: box != nil, isSecret: box?.key.secret ?? !element.style.secretText.isEmpty, isEmpty: box?.string.length == 0,
                                      isDisplayed: textLayer.map { $0.displayedBox === box } == true || painted,
                                      isPlain: box?.key.host == nil && textLayer?.roll == nil && textLayer?.letters == nil && textLayer?.morph == nil && textLayer?.shader == nil)
            let (omitted, clip) = facts.omission { layer.flatMap { findClip(in: $0, root: rootLayer, viewport: false) } }
            if let omitted { omissions.insert(omitted) }
            guard let box, let clip else { return }
            let revealed = textLayer?.revealed == true
            let origin = TextLayer.origin(box, bounds: textLayer?.bounds ?? CGRect(origin: .zero, size: element.frame.size), inset: element.style.padding, align: element.style.textAlign)
            let shift = textLayer == nil ? CGPoint(x: origin.x + offset.x, y: origin.y + offset.y) : origin
            var group = LoomFindGlyphGroup()
            box.forEachFindGlyph(revealed: revealed, color: textLayer?.color ?? theme.color(element.effectiveForeground, default: "text"), budget: &budget) { glyph in
                if let glyph = glyph.moved(by: shift, visibleIn: clip) { group.append(glyph) }
            }
            segments += state.registry.add(group, of: box.string) { sourceRange, glyphs in
                LoomRenderedTextState.Entry(element: element, layer: layer, box: box, sourceRange: sourceRange, glyphs: glyphs,
                                            flatGeneration: textLayer == nil ? flat?.generation : nil, revealed: revealed)
            }
        }
        func visit(_ element: Element, flat: FlatLayer? = nil, offset: CGPoint = .zero) {
            guard budget >= 0, !element.style.hidden, element.style.opacity > 0 else { return }
            if element.isLazy, element.children.count < element.rowCount { omissions.insert(.unrealizedContent) }
            let ownFlat = element.renderObject as? FlatLayer
            let flat = ownFlat ?? flat
            let offset = ownFlat != nil ? CGPoint.zero : (element.kind.isTransparent ? offset : CGPoint(x: offset.x + element.frame.minX, y: offset.y + element.frame.minY))
            if element.kind == .text { read(element, flat: flat, offset: offset) }
            for child in element.children where element.hostsChosenAlternative(child) {
                visit(child, flat: flat, offset: flat == nil ? .zero : offset)
            }
        }
        if !hidden { visit(root) }
        if budget < 0 { omissions.insert(.limitExceeded) }
        return LoomRenderedTextSnapshot(generation: state.generation, segments: segments, omissions: omissions)
    }

    public func isCurrent(_ snapshot: LoomRenderedTextSnapshot) -> Bool {
        precondition(Thread.isMainThread)
        return !hasPendingUpdate && renderedTextState?.generation == snapshot.generation
    }

    public func rects(for match: LoomRenderedTextMatch) -> [CGRect] {
        precondition(Thread.isMainThread)
        guard let entry = findEntry(match), let layer = entry.layer, let root = self.layer,
              let clip = findClip(in: layer, viewport: true) else { return [] }
        let presented = layer.presentation() ?? layer
        let destination = root.presentation() ?? root
        return entry.rects(of: match, in: clip).compactMap { presented.convert($0, to: destination).cut(to: bounds) }
    }

    @discardableResult
    public func reveal(_ match: LoomRenderedTextMatch) -> Bool {
        precondition(Thread.isMainThread)
        guard let entry = findEntry(match), let layer = entry.layer, var reveal = FindReveal(entry.rects(of: match)) else { return false }
        let scrolls = entry.element?.parent.map { sequence(first: $0, next: \.parent).filter(\.kind.isScroll) } ?? []
        for scroll in scrolls {
            guard let content = (scroll.renderObject as? ScrollLayer)?.content else { return false }
            let convert = { (rect: CGRect) in layer.convert(rect, to: content) }
            if scroll.kind == .scroll {
                let geometry = LoomRevealGeometry(viewport: scroll.frame.height, insetTop: scroll.contentInsetTop, insetBottom: scroll.contentInsetBottom, contentHeight: scroll.contentSize.height, scale: renderer.scale)
                if let y = reveal.offset(in: geometry, convert: convert) { self.scroll(scroll, toOffset: y, animated: false) }
            } else {
                self.scroll(scroll, byX: reveal.distance(from: scroll.scrollOffset.x, viewport: scroll.frame.width, content: scroll.contentSize.width, convert: convert))
            }
        }
        return true
    }

    @discardableResult
    public func setFindHighlights(_ matches: [LoomRenderedTextMatch], selected: LoomRenderedTextMatch? = nil, color: CGColor, selectedColor: CGColor) -> Bool {
        precondition(Thread.isMainThread)
        guard let state = renderedTextState else { return matches.isEmpty && selected == nil }
        state.clearHighlights()
        guard state.registry.accepts(matches, selected: selected) else { return false }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        var highlights = FindHighlights<CALayer>()
        for run in FindHighlights<CALayer>.runs(matches) {
            guard let first = run.first, let entry = findEntry(first), let layer = entry.layer, let root = self.layer else { return false }
            guard let clip = findClip(in: layer, viewport: true) else { continue }
            let presented = layer.presentation() ?? layer
            let destination = root.presentation() ?? root
            for match in run {
                let rects = entry.rects(of: match, in: clip)
                guard rects.contains(where: { presented.convert($0, to: destination).cut(to: bounds) != nil }) else { continue }
                highlights.add(rects, to: layer, selected: match == selected)
            }
        }
        for (layer, normal, active) in highlights.marks {
            for (rects, fill) in [(normal, color), (active, selectedColor)] where !rects.isEmpty {
                let path = CGMutablePath()
                path.addRects(rects)
                let overlay = CAShapeLayer()
                overlay.actions = ["path": NSNull(), "fillColor": NSNull(), "position": NSNull(), "bounds": NSNull()]
                overlay.path = path
                overlay.fillColor = fill
                layer.addSublayer(overlay)
                state.overlays.append(overlay)
            }
        }
        return true
    }

    public func clearFindHighlights() {
        precondition(Thread.isMainThread)
        renderedTextState?.clearHighlights()
    }

    func invalidateRenderedText() {
        accessibilityGroupContext = nil
        guard let state = renderedTextState else { return }
        state.invalidate()
        guard state.registry.startNotifying(onRenderedTextInvalidated != nil) else { return }
        DispatchQueue.main.async { [weak self, weak state] in
            guard let self, let state, self.renderedTextState === state else { return }
            state.registry.notified()
            self.onRenderedTextInvalidated?()
        }
    }

    private func findEntry(_ match: LoomRenderedTextMatch) -> LoomRenderedTextState.Entry? {
        guard !hasPendingUpdate, !isHiddenOrHasHiddenAncestor, let entry = renderedTextState?.registry.entry(for: match),
              let element = entry.element, let layer = entry.layer, let box = entry.box, element.textLayout as? TextBox === box else { return nil }
        if let text = layer as? TextLayer {
            guard text.owner === element, text.displayedBox === box, text.revealed == entry.revealed else { return nil }
        } else if let flat = layer as? FlatLayer {
            guard flat.generation == entry.flatGeneration, flat.displayedGeneration == flat.generation else { return nil }
        } else { return nil }
        return findClip(in: layer, viewport: false) == nil ? nil : entry
    }

    private func findClip(in source: CALayer, viewport: Bool) -> CGRect? {
        Self.findClip(in: source, root: layer, viewport: viewport)
    }

    private static func findClip(in source: CALayer, root: CALayer?, viewport: Bool) -> CGRect? {
        guard let root else { return nil }
        let bounds = source is TextLayer ? source.bounds.insetBy(dx: -TextLayer.outset.width, dy: -TextLayer.outset.height) : source.bounds
        let layers = sequence(first: source, next: \.superlayer).lazy.map { ancestor -> FindClipLayer in
            let isPlain = !ancestor.isHidden && ancestor.opacity > 0 && ancestor.mask == nil
                && (ancestor as? LoomLayer)?.shader == nil && (ancestor as? LoomLayer)?.hasFilters != true
                && CATransform3DIsAffine(ancestor.transform) && CATransform3DIsIdentity(ancestor.sublayerTransform)
            return FindClipLayer(isRoot: ancestor === root, isPlain: isPlain, clips: ancestor.masksToBounds, scrolls: ancestor is ScrollLayer, cornerRadius: ancestor.cornerRadius) {
                let from = viewport ? (ancestor.presentation() ?? ancestor) : ancestor
                let to = viewport ? (source.presentation() ?? source) : source
                return FindClipLayer.Placement(zero: from.convert(CGPoint.zero, to: to), x: from.convert(CGPoint(x: 1, y: 0), to: to),
                                               y: from.convert(CGPoint(x: 0, y: 1), to: to), bounds: from.convert(ancestor.bounds, to: to))
            }
        }
        return FindClip.rect(bounds, through: layers, viewport: viewport)
    }
}
