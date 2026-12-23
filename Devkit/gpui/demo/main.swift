// Shows the 64 GPUI demo animations in a window and writes frame timing to
// JSON. A render thread owns the surface and is paced by the layer's
// drawable queue, so waiting for a drawable never delays the main thread. Usage:
//   LoomGPUIDemo [seconds] [stats.json] [recording.mov] [scene index or -1]
import AppKit

let arguments = CommandLine.arguments
let duration = arguments.count > 1 ? Double(arguments[1]) ?? 12 : 12
let statsPath = arguments.count > 2 ? arguments[2] : "demo-live.json"
let recordingPath = arguments.count > 3 && !arguments[3].isEmpty ? arguments[3] : nil
let sceneIndex = arguments.count > 4 ? Int32(arguments[4]) ?? -1 : -1
let size = CGSize(width: 1600, height: 900)

final class MetalView: NSView {
    override func makeBackingLayer() -> CALayer { CAMetalLayer() }
    override var isFlipped: Bool { true }
}

final class Demo: NSObject, NSApplicationDelegate {
    var window: NSWindow!
    var view: MetalView!
    var surface: UInt64 = 0
    var start: CFTimeInterval = 0
    var last: CFTimeInterval = 0
    var intervals = [Double]()
    var calls = [Double]()
    var failures = 0
    var events = [Double]()
    var recorder: Process?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let screen = NSScreen.main!
        // Bottom-right, away from where other tools open windows.
        let origin = CGPoint(x: screen.visibleFrame.maxX - size.width - 24, y: screen.visibleFrame.minY + 24)
        window = NSWindow(contentRect: CGRect(origin: origin, size: size), styleMask: [.titled],
                          backing: .buffered, defer: false)
        window.title = "Loom GPUI · 64 animations"
        view = MetalView(frame: CGRect(origin: .zero, size: size))
        view.wantsLayer = true
        window.contentView = view
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)

        let layer = view.layer as! CAMetalLayer
        let scale = window.backingScaleFactor
        layer.contentsScale = scale
        let pixels = CGSize(width: size.width * scale, height: size.height * scale)
        layer.drawableSize = pixels
        layer.maximumDrawableCount = 3
        let address = UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque())
        let thread = Thread { [self] in
            surface = loom_gpui_v2_attach(OpaquePointer(bitPattern: address),
                                          UInt32(pixels.width), UInt32(pixels.height), Float(scale))
            guard surface != 0 else { fatalError("attach failed") }
            start = CACurrentMediaTime()
            while CACurrentMediaTime() - start < duration {
                autoreleasepool { tick() }
            }
            DispatchQueue.main.async { self.finish() }
        }
        thread.qualityOfService = .userInteractive
        thread.name = "LoomGPUI render"
        thread.start()

        if let recordingPath {
            // screencapture takes a rectangle in points from the top-left of the main display.
            let frame = window.contentLayoutRect
            let onScreen = window.convertToScreen(frame)
            let top = screen.frame.maxY - onScreen.maxY
            let rect = "\(Int(onScreen.minX)),\(Int(top)),\(Int(onScreen.width)),\(Int(onScreen.height))"
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                let process = Process()
                process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
                process.arguments = ["-v", "-V", String(Int(duration - 2)), "-R", rect, recordingPath]
                try? process.run()
                self.recorder = process
            }
        }
    }

    var lastPresent: Double = 0
    let refresh = 1 / Double(NSScreen.main!.maximumFramesPerSecond)

    func tick() {
        let now = CACurrentMediaTime()
        if last != 0 { intervals.append((now - last) * 1000) }
        last = now
        // Animate to the refresh this frame should appear on, so the time a
        // frame shows does not depend on how long it waits for a drawable.
        var target = now + refresh
        if lastPresent > 0 {
            target = lastPresent + refresh * max(1, ((now - lastPresent) / refresh).rounded(.up) + 1)
        }
        let ms = loom_gpui_v2_demo(surface, target - start, Float(size.width), Float(size.height), sceneIndex)
        if ms < 0 { failures += 1 } else { calls.append(ms) }
        drain()
    }

    func drain() {
        var buffer = [Double](repeating: 0, count: 3 * 64)
        let count = buffer.withUnsafeMutableBufferPointer {
            loom_gpui_v2_demo_events(LoomDoubles(data: $0.baseAddress, length: $0.count))
        }
        var i = 0
        while i + 2 < Int(count) {
            if buffer[i] == 2 && buffer[i + 1] > 0 { lastPresent = buffer[i + 1] }
            i += 3
        }
        events.append(contentsOf: buffer[..<Int(count)])
    }

    func finish() {
        recorder?.waitUntilExit()
        drain()
        var dropped = 0
        var waits = [Double](), encodes = [Double](), gpu = [Double](), presented = [Double]()
        var i = 0
        while i + 2 < events.count {
            switch events[i] {
            case 0: waits.append(events[i + 1] * 1000); encodes.append(events[i + 2] * 1000)
            case 1: gpu.append(events[i + 1] * 1000)
            default: if events[i + 1] > 0 { presented.append(events[i + 1]) } else { dropped += 1 }
            }
            i += 3
        }
        let presentIntervals = zip(presented.dropFirst(), presented).map { ($0 - $1) * 1000 }.filter { $0 > 0 }
        let refresh = 1000 / Double(NSScreen.main!.maximumFramesPerSecond)
        func summary(_ values: [Double]) -> [String: Double] {
            let sorted = values.sorted()
            guard !sorted.isEmpty else { return [:] }
            func at(_ q: Double) -> Double { sorted[min(sorted.count - 1, Int(Double(sorted.count - 1) * q))] }
            return ["count": Double(sorted.count), "mean": sorted.reduce(0, +) / Double(sorted.count),
                    "p50": at(0.5), "p95": at(0.95), "p99": at(0.99), "max": sorted.last!]
        }
        let late = presentIntervals.filter { $0 > refresh * 1.5 }.count
        let stats: [String: Any] = [
            "seconds": duration, "refresh_hz": NSScreen.main!.maximumFramesPerSecond,
            "pixels": [Int(size.width * window.backingScaleFactor), Int(size.height * window.backingScaleFactor)],
            "frames": calls.count, "failures": failures,
            "call_ms": summary(calls), "loop_interval_ms": summary(intervals),
            "drawable_wait_ms": summary(waits), "encode_ms": summary(encodes), "gpu_ms": summary(gpu),
            "present_interval_ms": summary(presentIntervals), "late_presents": late,
            "presented": presented.count, "dropped_drawables": dropped,
            "scene": Int(sceneIndex),
        ]
        let data = try! JSONSerialization.data(withJSONObject: stats, options: [.prettyPrinted, .sortedKeys])
        try! data.write(to: URL(fileURLWithPath: statsPath))
        print(String(data: data, encoding: .utf8)!)
        NSApp.terminate(nil)
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = Demo()
app.delegate = delegate
app.run()
