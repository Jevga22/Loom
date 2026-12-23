import Foundation
import LoomCore
import LoomCompiler
import LoomUI
import LoomBenchSupport

func createBench(sections: Int, iterations: Int) {
    let section = """
        VStack(spacing: 4, alignment: .leading) {
            HStack(spacing: 6) {
                Circle().fill(.accent).frame(width: 24, height: 24)
                Text("Name").font(size: 14, weight: "semibold")
                Spacer()
                Text("12:00").font(size: 12).color(.secondary)
            }
            Text("Body text of a post").font(size: 14).lineLimit(3)
            HStack(spacing: 8) { Text("1"); Text("2"); Text("3"); Rect().frame(width: 8, height: 8) }
        }.padding(8).fillWidth()
    """
    let source = """
    state open = false
    VStack(spacing: 0) {
        Text("Header").font(size: 17, weight: "semibold")
        if open {
            VStack(spacing: 0) {
    \(Array(repeating: section, count: sections).joined(separator: "\n"))
            }
        }
    }.fillWidth()
    """
    let document = try! LoomCompiler.compile(source)
    print("create: \(document.nodes.count) nodes, \(iterations) views each")
    for renders in [false, true] {
        var times: [Double] = []
        var counts: [Double] = []
        var keep: [LoomView] = []
        for _ in 0..<iterations {
            let i0 = Double(LoomBenchCounters.counters()?.instructions ?? 0)
            let t0 = LoomTraceClock.uptime()
            let view = LoomView(document: document, theme: .light, frame: CGRect(x: 0, y: 0, width: 400, height: 600), trust: .app, rendersInitially: renders)
            let t1 = LoomTraceClock.uptime()
            counts.append(Double(LoomBenchCounters.counters()?.instructions ?? 0) - i0)
            times.append((t1 - t0) * 1_000_000)
            keep.append(view)
            if keep.count > 16 { keep.removeFirst() }
        }
        let sortedTimes = times.sorted(), sortedCounts = counts.sorted()
        print(String(format: "create rendersInitially=%@: median %.1f µs, p10 %.1f µs, %.0f k instructions", renders ? "true" : "false",
                     sortedTimes[sortedTimes.count / 2], sortedTimes[sortedTimes.count / 10], sortedCounts[sortedCounts.count / 2] / 1000))
    }
    exit(0)
}
