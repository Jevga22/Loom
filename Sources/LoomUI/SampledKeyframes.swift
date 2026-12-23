import Foundation
import LoomCore

typealias LoomSampledTrack = LoomSampledKeyframeTrack<LoomLayer>

final class LoomSampledKeyframes {
    static var enabled = true
    static let tracks = ["opacity", "x", "y"]

    weak var renderer: Renderer?
    private var tracks: [ObjectIdentifier: LoomSampledTrack] = [:]
    private var anchors: [ObjectIdentifier: (LoomKeyframeTimeline, CFTimeInterval)] = [:]

    func timeline(_ track: LoomSampledTrack) -> (LoomKeyframeTimeline, CFTimeInterval)? {
        guard let clock = track.clock, let timeline = clock.style.keyframes?.timeline else { return nil }
        let key = ObjectIdentifier(clock)
        if let known = anchors[key], known.0 == timeline { return known }
        let anchored = (timeline, local(timeline.since))
        anchors[key] = anchored
        return anchored
    }
    private var stop: (() -> Void)?

    var count: Int { tracks.count }
    var running: Bool { stop != nil }

    init(renderer: Renderer) {
        self.renderer = renderer
    }

    var now: CFTimeInterval { local(LoomHostClock.now) }

    func local(_ media: CFTimeInterval) -> CFTimeInterval {
        guard let view = renderer?.hostView as? LoomView, let layer = view.layer else { return media }
        if layer.speed == 0 { return layer.timeOffset }
        return layer.convertTime(media, from: nil)
    }

    func add(_ track: LoomSampledTrack, to layer: LoomLayer) {
        layer.sampledTrack = track
        tracks[ObjectIdentifier(layer)] = track
        track.apply(at: now, timeline: timeline(track), force: true)
        if track.finished {
            finish(track, layer)
            return
        }
        if stop == nil, let view = renderer?.hostView as? LoomView {
            stop = view.loomFrames(maxFps: 0) { [weak self] _ in self?.tick() }
        }
    }

    func reapply(_ layer: LoomLayer) {
        guard let track = layer.sampledTrack else { return }
        track.apply(at: now, timeline: timeline(track), force: true)
        if track.finished { finish(track, layer) }
    }

    func cancel(_ layer: LoomLayer) {
        guard let track = layer.sampledTrack else { return }
        layer.sampledTrack = nil
        tracks[ObjectIdentifier(layer)] = nil
        restore(track, layer)
        stopIfIdle()
    }

    func retime(_ owner: Element) {
        let time = now
        for (_, track) in tracks where track.clock === owner {
            guard let layer = track.layer, layer.sampledTrack === track else { continue }
            track.apply(at: time, timeline: timeline(track), force: true)
            if track.finished { finish(track, layer) }
        }
    }

    func tick() {
        let target = (renderer?.hostView as? LoomView)?.frameClock?.frameTarget ?? 0
        let time = local(target > 0 ? target : LoomHostClock.now)
        for (id, track) in tracks {
            guard let layer = track.layer, layer.sampledTrack === track else {
                tracks[id] = nil
                continue
            }
            track.apply(at: time, timeline: track.clock == nil ? nil : timeline(track), force: false)
            if track.finished { finish(track, layer) }
        }
        stopIfIdle()
    }

    private func finish(_ track: LoomSampledTrack, _ layer: LoomLayer) {
        layer.sampledTrack = nil
        tracks[ObjectIdentifier(layer)] = nil
        restore(track, layer)
        stopIfIdle()
    }

    private func stopIfIdle() {
        guard tracks.isEmpty else { return }
        anchors.removeAll()
        guard let stop else { return }
        self.stop = nil
        stop()
    }

    private func restore(_ track: LoomSampledTrack, _ layer: LoomLayer) {
        LoomLayerTransaction.begin(animated: false)
        if let e = layer.owner {
            if track.writesOpacity {
                let opacity = Float(e.style.opacity)
                if layer.modelOpacity != opacity { layer.opacity = opacity }
            }
            if track.writesTransform { renderer?.applyTransform(e, layer, e.style) }
        }
        track.group?.remove()
        track.group = nil
        if track.writesText, let text = layer as? TextLayer { text.endSampledText() }
        LoomLayerTransaction.commit()
    }
}

extension Renderer {
    func sampleKeyframes(_ e: Element, _ l: LoomLayer, _ k: LoomKeyframes) -> LoomKeyframes? {
        guard LoomSampledKeyframes.enabled, k.since != nil || k.delay == 0, !k.globalPhase, e.style.scrub == nil, k.settle == 0, k.lists["matrix"] == nil,
              let view = hostView as? LoomView, view.trust != .untrusted else { return nil }
        var channels: [LoomSampledTrack.Channel] = []
        var rest = k
        rest.sampled = false
        for track in LoomSampledKeyframes.tracks {
            guard let values = k.values[track] else { continue }
            let sign: Double = track == "x" && e.mirroredInParent ? -1 : 1
            channels.append(.init(name: track, track: LoomKeyframeTrack(values.map { $0 * sign }, in: k, named: track)))
            rest.values[track] = nil
        }
        var frameKeys: [Double] = []
        var frames: [Any] = []
        if let texts = k.lists["text"], let text = l as? TextLayer, (text.box?.string.length ?? 0) == 0, text.glyphs == nil, text.textTrack == nil, !TextLayer.reducesMotion(),
           text.bounds.width > 0, text.bounds.height > 0, let drawn = textFrames(e, text, texts) {
            frames = drawn
            if let times = k.times, times.count == drawn.count {
                frameKeys = times + [1]
            } else {
                frameKeys = (0 ... drawn.count).map { Double($0) / Double(max(1, drawn.count)) }
            }
            rest.lists["text"] = nil
            text.beginSampledText()
        }
        guard !channels.isEmpty || !frames.isEmpty else { return nil }
        var group: LoomSampledTrack.Group?
        if let copies = k.copies, !frames.isEmpty, let text = l as? TextLayer, let y = channels.first(where: { $0.name == "y" })?.track, y.values.count == copies.spacing.count,
           let texts = k.lists["text"], let copyFrames = textFrames(e, text, texts, color: ColorRef(copies.color).map { theme.color($0, default: "secondary") } ?? theme.color(nil, default: "secondary")) {
            let makeLayer = {
                let c = LoomPlaneLayer.make()
                c.anchorPoint = .zero
                c.frame = text.bounds
                c.contentsGravity = .center
                c.contentsScale = text.contentsScale
                c.opacity = 0
                return c
            }
            let head = makeLayer()
            let others = (1 ..< copies.count).map { _ in makeLayer() }
            func weight(_ n: Int, _ i: Int) -> Double { n >= 0 && n < copies.weights.count && i < copies.weights[n].count ? copies.weights[n][i] : 0 }
            let offsets = (1 ..< copies.count).map { i in
                LoomSampledTrack.Channel(name: "copy", track: LoomKeyframeTrack(copies.spacing.indices.map { j in
                    let n = Int(copies.counts[j].rounded())
                    return n > 1 ? -copies.spacing[j] * min(1, Double(i) / Double(n - 1)) : 0
                }, alongside: y))
            }
            let fades = (1 ..< copies.count).map { i in
                LoomSampledTrack.Channel(name: "copy", track: LoomKeyframeTrack(copies.spacing.indices.map { j in
                    let n = Int(copies.counts[j].rounded())
                    return n > i ? copies.alpha[j] * weight(n, i) : 0
                }, alongside: y))
            }
            LoomLayerTransaction.still {
                text.addSublayer(head)
                others.forEach { text.addSublayer($0) }
                text.opacity = 1
            }
            group = LoomSampledTrack.Group(head: head, copies: others, frames: copyFrames, offsets: offsets, fades: fades)
        }
        var timed = k
        timed.duration = min(k.duration, limits.duration)
        timed.delay = min(k.delay, limits.duration)
        timed.repeatCount = min(k.repeatCount, limits.repeats)
        let anchor = k.since.map { l.convertTime($0, from: nil) } ?? view.animationLocalTime
        let track = LoomSampledTrack(layer: l, start: anchor + timed.delay, keyframes: timed, channels: channels, frameKeys: frameKeys, frames: frames)
        track.group = group
        if timed.repeatCount == 0, !timed.autoreverse {
            var parent = e.parent
            while let p = parent {
                if p.style.keyframes?.timeline != nil {
                    track.clock = p
                    break
                }
                parent = p.parent
            }
        }
        sampled.add(track, to: l)
        return rest
    }
}
