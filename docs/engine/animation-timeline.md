# Layer animation timeline

`LoomAnimationTimeline` lives in [LoomCoreAnimation](core-animation.md). A host owns
its layer tree, creates a handle for each layer and applies a batch of changes whenever
the timeline emits a frame. The timeline owns interpolation for position X,
position Y and opacity. Coordinates use the host's units and anchor point.
All timestamps are seconds on one nonnegative monotonic clock.

```swift
import LoomCoreAnimation

let timeline = LoomAnimationTimeline { updates in
    for update in updates {
        print(ObjectIdentifier(update.layer), update.property, update.value)
    }
}
let page = timeline.makeLayer(.init(opacity: 0.25))
let slide = LoomAnimationTiming(kind: .timing("linear"), duration: 0.3, delay: 0)
timeline.commit(at: 0) {
    $0.set(page, .positionX, to: 120, timing: slide)
    $0.set(page, .opacity, to: 1, timing: slide)
}
timeline.advance(to: 0.15)
let settle = LoomAnimationTiming(kind: .timing("easeOut"), duration: 0.2, delay: 0)
timeline.commit(at: 0.15) {
    $0.set(page, .positionX, to: 20, timing: settle)
}
timeline.advance(to: 0.35)
```

At the second commit, the model position becomes 20 while the presentation
starts from 60. The original fade continues. Each host supplies the initial
state to its renderer. Frame batches contain only changed presentation values.

## Host contract

- Serialize all calls on the render loop. Apply a batch synchronously without
  starting additional animations on the same properties. Call `advance(to:)`
  while `hasAnimations` is true. Earlier timestamps clamp to the last time.
- A handle's identity is its generation. Keep it while the layer is mounted,
  call `remove` when retiring it and create another handle on reuse. Removal
  cancels active tracks. A retired handle cannot write to its replacement.
- The last write to a property wins within a transaction. An interruption
  samples the previous track at commit time, even after skipped frames.
  Omit timing for an immediate update, including reduced motion.
- Completion receives `true` on success and `false` on cancellation, invalid
  input or supersession. Each transaction delivers its changed values, then
  its completions, before starting the next transaction. This also applies
  to rejected transactions and changes that need no rendering.
- A renderer, binding observer or completion can call `commit` or `advance`.
  The transaction builder runs immediately, but the timeline applies the work
  in submission order after the current delivery. For example, if rendering
  queues B and the first completion queues C, the remaining completions still
  see A's presentation, then B runs before C. The outermost call drains the
  queue before returning. Do not rely on a nested call updating state inline.
- `remove` detaches the handle and stops its active tracks immediately, even
  inside a renderer. Their cancellation callbacks join the same queue as a
  group. Writes still waiting for that handle fail when applied. Release
  captures that would keep an active timeline alive indefinitely.
- Use named timing, cubic Bézier or the same spring curves available through
  `LoomCore.LoomCurve`. Optional keyframes give intermediate scalar values at
  strictly increasing fractions between zero and one. The timing function
  maps elapsed time before segment interpolation. Opacity stays in 0...1.
  A spring may overshoot a position. Native spring settling time can differ.
- On macOS, `LoomCoreAnimationCA.LoomQuartzRenderer` with
  `LoomAnimationTimeline(render: renderer.render)` writes the values to `CALayer`
  instances. The adapter disables implicit actions. Existing navigation uses the
  shared basic transition plan and submits native animations once. Avoid mixing
  the two paths on one property.

## Timing individual intervals

To pause, jump to 20, ease up to 80 and coast back to 60 in one track:

```swift
let marker = timeline.makeLayer()
let motion = LoomAnimationTiming(kind: .timing("linear"), duration: 2, delay: 0)
timeline.commit(at: 1) {
    $0.set(marker, .positionX, to: 60, timing: motion, keyframes: [
        .init(time: 0.25, value: 20), .init(time: 0.75, value: 80)
    ], segments: [.hold, .eased(.easeIn), .linear])
}
```

The first interval starts at the presentation sampled at commit time. The
last ends at `to`. Supply one `StrokeKeyframes.Segment` per interval, so two
interior keys need three entries and no interior keys need one. Omit
`segments` for all-linear interpolation. A count mismatch, including an
explicit empty array, fails the write without replacing a running track.

The track timing maps elapsed time to progress first. A linear track makes
key times fractions of the duration after the delay. A spring can cross the
same key repeatedly. Each sample selects its interval from that progress:

- `.hold` keeps the left value until the right key, then takes the right value.
- `.linear` interpolates proportionally and extrapolates beyond the outer keys.
- `.eased` applies a `StrokeKeyframes.Easing` to the fraction within the
  interval. Input outside the interval stops at the endpoint. Bézier output
  may overshoot; only opacity is constrained to 0...1.

Interruptions use the same sampling rules even if no frame was drawn at the
interruption time. Reaching the destination during a spring excursion does
not complete the track early.

## Reproduce the offscreen comparison

Use a Mac with Metal and macOS 10.15 or later, Swift 5.9 or later.
Run from the repository root, without concurrent builds.

```sh
swift build --build-system native -c release --product loombench
bin="$(swift build --build-system native -c release --show-bin-path)/loombench"
for layers in 1 64; do
  for fps in 60 120; do
    for mode in verify apple loom; do
      "$bin" animation "$mode" "$layers" "$fps"
    done
  done
done
```

Each 512 × 512 sRGB scene has 1 or 64 squares, each 12 × 12 pixels.
Over one second each moves 120 pixels horizontally and fades from 0.25 to 1.
Native `CABasicAnimation` uses a linear cubic with evenly spaced control
points. The portable timeline samples linear progress at the same times.
Both paths drive a paused layer tree through `CARenderer` on the same Metal
device. Each run prints JSON with the GPU identifier; compare only runs from the same
device. The verification run reads every BGRA pixel including both endpoints
at 60 and 120 samples per second. It checks visible area, horizontal extent
and opacity, and fails above a one-level channel difference. The JSON records
the actual maximum and differing pixel count.

Each timed process warms up for a full cycle. Setup, the first completed
frame and frames 1 through the final sample are separate measurements.
Per-frame wall time includes updating the tree, clearing the texture, flushing
transactions, rendering and waiting for a barrier on the renderer's Metal
queue. Readback stays outside the timed runs. Samples are unpaced. This
measures serialized offscreen cost, with no display refresh or dropped-frame
measurement. CPU covers user and system time in the benchmark process.
Peak RSS spans the process lifetime including warmup.

For paired results, repeat the `apple` and `loom` runs in fresh processes,
alternate which goes first and compare medians across pairs.
