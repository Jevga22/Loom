import LoomCore

final class LoomSampledTrack {
    struct Channel {
        let path: String
        let track: LoomKeyframeTrack
        var shown: Double?
    }

    final class Group {
        let layers: LoomSampledTextLayers
        let frames: [Any]
        var offsets: [Channel]
        var fades: [Channel]

        init(layers: LoomSampledTextLayers, frames: [Any], offsets: [Channel], fades: [Channel]) {
            self.layers = layers
            self.frames = frames
            self.offsets = offsets
            self.fades = fades
        }
    }

    weak var layer: LoomLayer?
    weak var clock: Element?
    var group: Group?
    let time: LoomKeyframeClock
    var channels: [Channel]
    let frameKeys: [Double]
    let frames: [Any]
    var shownFrame = -2
    private(set) var finished = false

    init(layer: LoomLayer, start: CFTimeInterval, keyframes k: LoomKeyframes, channels: [Channel], frameKeys: [Double], frames: [Any]) {
        self.layer = layer
        time = LoomKeyframeClock(k, start: start)
        self.channels = channels
        self.frameKeys = frameKeys
        self.frames = frames
    }

    var writesText: Bool { !frames.isEmpty }
    var writesOpacity: Bool { channels.contains { $0.path == "opacity" } }
    var writesTransform: Bool { channels.contains { $0.path != "opacity" } }

    func frameIndex(at u: Double) -> Int {
        var index = 0
        while index < frames.count - 1, u >= frameKeys[index + 1] { index += 1 }
        return index
    }

    func apply(at now: CFTimeInterval, timeline: (LoomKeyframeTimeline, CFTimeInterval)?, force: Bool) {
        guard let layer, layer.sampledTrack === self else { return }
        let warp = timeline.flatMap { LoomKeyframeWarp($0.0, since: $0.1, duration: time.duration, at: now) }
        guard let u = timeline == nil ? time.progress(at: now) : warp?.progress else {
            finished = true
            return
        }
        LoomLayerTransaction.begin(animated: false)
        func sample(_ c: Channel) -> Double { warp.map { c.track.value(at: $0) } ?? c.track.value(at: u) }
        for index in channels.indices {
            let v = sample(channels[index])
            guard force || channels[index].shown != v else { continue }
            channels[index].shown = v
            if channels[index].path == "opacity" {
                if let group { group.layers.head.opacity = Float(v) } else { layer.opacity = Float(v) }
            } else {
                layer.setValue(v, forKeyPath: channels[index].path)
            }
        }
        if let group {
            if layer.modelOpacity != 1 { layer.opacity = 1 }
            for index in group.layers.copies.indices {
                let y = sample(group.offsets[index])
                if force || group.offsets[index].shown != y {
                    group.offsets[index].shown = y
                    group.layers.copies[index].setValue(y, forKeyPath: "transform.translation.y")
                }
                let alpha = sample(group.fades[index])
                if force || group.fades[index].shown != alpha {
                    group.fades[index].shown = alpha
                    group.layers.copies[index].opacity = Float(alpha)
                }
            }
        }
        if !frames.isEmpty {
            let index = frameIndex(at: u)
            if force || index != shownFrame {
                shownFrame = index
                let frame = frames[index]
                if let group {
                    group.layers.display(frame, copy: group.frames[index])
                } else {
                    layer.contents = frame is NSNull ? nil : frame
                }
            }
        }
        LoomLayerTransaction.commit()
    }
}

final class LoomSampledKeyframes {
    static var enabled = true
    static let tracks = ["opacity", "x", "y"]
    static let paths = ["opacity": "opacity", "x": "transform.translation.x", "y": "transform.translation.y"]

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

    var now: CFTimeInterval { local(LoomLayerTransaction.mediaTime) }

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
        let time = local(target > 0 ? target : LoomLayerTransaction.mediaTime)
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
        track.group?.layers.remove()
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
            guard let values = k.values[track], let path = LoomSampledKeyframes.paths[track] else { continue }
            let sign: Double = track == "x" && e.mirroredInParent ? -1 : 1
            channels.append(.init(path: path, track: LoomKeyframeTrack(values.map { $0 * sign }, in: k, named: track)))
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
        if let copies = k.copies, !frames.isEmpty, let text = l as? TextLayer, let y = channels.first(where: { $0.path == "transform.translation.y" })?.track, y.values.count == copies.spacing.count,
           let texts = k.lists["text"], let copyFrames = textFrames(e, text, texts, color: ColorRef(copies.color).map { theme.color($0, default: "secondary") } ?? theme.color(nil, default: "secondary")) {
            let layers = LoomSampledTextLayers(source: text, count: copies.count)
            func weight(_ n: Int, _ i: Int) -> Double { n >= 0 && n < copies.weights.count && i < copies.weights[n].count ? copies.weights[n][i] : 0 }
            let offsets = (1 ..< copies.count).map { i in
                LoomSampledTrack.Channel(path: "copy", track: LoomKeyframeTrack(copies.spacing.indices.map { j in
                    let n = Int(copies.counts[j].rounded())
                    return n > 1 ? -copies.spacing[j] * min(1, Double(i) / Double(n - 1)) : 0
                }, alongside: y))
            }
            let fades = (1 ..< copies.count).map { i in
                LoomSampledTrack.Channel(path: "copy", track: LoomKeyframeTrack(copies.spacing.indices.map { j in
                    let n = Int(copies.counts[j].rounded())
                    return n > i ? copies.alpha[j] * weight(n, i) : 0
                }, alongside: y))
            }
            layers.install(on: text)
            group = LoomSampledTrack.Group(layers: layers, frames: copyFrames, offsets: offsets, fades: fades)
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
