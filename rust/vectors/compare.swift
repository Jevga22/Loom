import Foundation
import LoomCore
import LoomGeometry

struct Input {
    let bytes: [UInt8]
    var at = 0

    mutating func take(_ count: Int) -> [UInt8] {
        defer { at += count }
        return Array(bytes[at..<at + count])
    }

    mutating func rest() -> [UInt8] { take(bytes.count - at) }
    mutating func u8() -> UInt8 { take(1)[0] }
    mutating func u32() -> UInt32 { take(4).reversed().reduce(0) { $0 << 8 | UInt32($1) } }
    mutating func i32() -> Int32 { Int32(bitPattern: u32()) }
    mutating func u64() -> UInt64 { take(8).reversed().reduce(0) { $0 << 8 | UInt64($1) } }
    mutating func float() -> Float { Float(bitPattern: u32()) }
    mutating func double() -> Double { Double(bitPattern: u64()) }
    mutating func count() -> Int { Int(u32()) }
    mutating func text(_ count: Int) -> String { String(decoding: take(count), as: UTF8.self) }
}

struct Output {
    var bytes: [UInt8] = []

    mutating func u32(_ value: UInt32) { for shift in stride(from: 0, to: 32, by: 8) { bytes.append(UInt8(truncatingIfNeeded: value >> UInt32(shift))) } }
    mutating func u64(_ value: UInt64) { for shift in stride(from: 0, to: 64, by: 8) { bytes.append(UInt8(truncatingIfNeeded: value >> UInt64(shift))) } }
    mutating func double(_ value: Double) { u64(value.isNaN ? 0x7ff8_0000_0000_0000 : value.bitPattern) }
    mutating func text(_ value: String) { bytes += Array(value.utf8) }
    mutating func line(_ value: String) { text(value + "\n") }
    mutating func transform(_ value: CGAffineTransform) { for part in [value.a, value.b, value.c, value.d, value.tx, value.ty] { double(Double(part)) } }
}

final class PathRecord: LoomPathSink, LoomCore.LoomPathSink {
    var output = Output(bytes: [61])

    private func add(_ verb: UInt8, _ points: CGPoint...) {
        output.bytes.append(verb)
        for point in points { output.double(Double(point.x)); output.double(Double(point.y)) }
    }

    func pathMove(_ point: CGPoint) { add(0, point) }
    func pathLine(_ point: CGPoint) { add(1, point) }
    func pathQuad(_ point: CGPoint, control: CGPoint) { add(2, control, point) }
    func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint) { add(3, control1, control2, point) }
    func pathClose() { add(4) }
}

struct CompiledRecord: SVGPathSink {
    static let isRuntimePath = false
    var output = Output()
    var coordinateCount: Int

    private mutating func add(_ verb: UInt8, _ values: Double...) {
        output.bytes.append(verb)
        for value in values { output.double(value) }
        coordinateCount += values.count
    }

    mutating func move(_ x: Double, _ y: Double) { add(0, x, y) }
    mutating func line(_ x: Double, _ y: Double) { add(1, x, y) }
    mutating func quad(_ a: Double, _ b: Double, _ x: Double, _ y: Double) { add(2, a, b, x, y) }
    mutating func cubic(_ a: Double, _ b: Double, _ c: Double, _ d: Double, _ x: Double, _ y: Double) { add(3, a, b, c, d, x, y) }
    mutating func close() { add(4) }
    mutating func continueArc() { add(5) }
}

func limits(_ input: inout Input) -> VectorLimits { [.app, .untrusted, .skinIcon][Int(input.u8()) % 3] }

func paint(_ input: inout Input) -> VectorPaint {
    let kind = input.u8(), value = input.i32()
    switch kind {
    case 0: return .none
    case 1: return .color(UInt32(bitPattern: value))
    case 2: return .current
    default: return .gradient(value)
    }
}

func nodes(_ input: inout Input) -> [VectorNode] {
    (0..<input.count()).map { _ in
        var node = VectorNode()
        node.group = input.u8() != 0
        node.evenOdd = input.u8() != 0
        node.cap = input.u8()
        node.join = input.u8()
        node.end = input.i32()
        node.transform = input.i32()
        node.opacity = input.float()
        node.clip = input.i32()
        node.verbStart = input.i32()
        node.verbCount = input.i32()
        node.pointStart = input.i32()
        node.fill = paint(&input)
        node.fillOpacity = input.float()
        node.stroke = paint(&input)
        node.strokeOpacity = input.float()
        node.strokeWidth = input.float()
        node.miter = input.float()
        node.dashStart = input.i32()
        node.dashCount = input.i32()
        node.dashOffset = input.float()
        node.effect = input.i32()
        return node
    }
}

func effect(_ input: inout Input) -> VectorEffect {
    var effect = VectorEffect()
    effect.blur = input.float()
    effect.isLinear = input.u8() != 0
    effect.drawsSource = input.u8() != 0
    for _ in 0..<input.count() {
        var shadow = VectorShadow()
        (shadow.dx, shadow.dy, shadow.blur, shadow.color) = (input.float(), input.float(), input.float(), input.u32())
        let kind = input.u8()
        (shadow.isInner, shadow.isSolid, shadow.isCutOut) = (kind & 1 != 0, kind & 2 != 0, kind & 4 != 0)
        effect.shadows.append(shadow)
    }
    return effect
}

func content(_ input: inout Input) -> VectorContent {
    var content = VectorContent()
    content.width = input.float()
    content.height = input.float()
    content.viewBox = (0..<4).map { _ in input.float() }
    content.align = input.u8()
    content.slice = input.u8() != 0
    content.verbs = input.take(input.count())
    content.points = (0..<input.count()).map { _ in input.float() }
    content.transforms = (0..<input.count()).map { _ in input.float() }
    content.dashes = (0..<input.count()).map { _ in input.float() }
    for _ in 0..<input.count() {
        var gradient = VectorGradient()
        gradient.radial = input.u8() != 0
        gradient.userSpace = input.u8() != 0
        gradient.spread = input.u8()
        gradient.transform = input.i32()
        gradient.coords = (0..<(gradient.radial ? 6 : 4)).map { _ in input.float() }
        for _ in 0..<input.count() {
            gradient.offsets.append(input.float())
            gradient.colors.append(input.u32())
        }
        content.gradients.append(gradient)
    }
    for _ in 0..<input.count() {
        var clip = VectorClip()
        clip.userSpace = input.u8() != 0
        clip.transform = input.i32()
        clip.start = input.i32()
        clip.end = input.i32()
        content.clips.append(clip)
    }
    content.effects = (0..<input.count()).map { _ in effect(&input) }
    content.clipNodes = nodes(&input)
    content.nodes = nodes(&input)
    return content
}

func describe(_ vector: LoomVector, _ output: inout Output) {
    let content = vector.content
    output.line("\(vector.digest) \(content.pointCount) \(content.dashes.count) \(content.effects.count)")
    for index in -2...4 { output.transform(content.transform(Int32(index))) }
    output.bytes += vector.encoded()
}

func answer(_ kind: UInt8, _ bytes: [UInt8]) -> [UInt8] {
    var input = Input(bytes: bytes), output = Output(bytes: [61])
    switch kind {
    case UInt8(ascii: "p"):
        let record = PathRecord()
        let data = String(decoding: bytes, as: UTF8.self)
        let whole = LoomPathData.parse(data, into: record)
        let bridged = PathRecord()
        precondition(LoomCore.LoomPathData.parse(data, into: bridged) == whole && bridged.output.bytes == record.output.bytes, data)
        return whole ? record.output.bytes : [33]
    case UInt8(ascii: "c"):
        let origin = (x: input.double(), y: input.double())
        let limit = Int(Int64(bitPattern: input.u64()))
        var record = CompiledRecord(coordinateCount: Int(input.u8()))
        let data = input.rest()
        var parser = SVGPathParser<CompiledRecord>([77] + data + [57], range: 1..<data.count + 1)
        return (parser.parse(from: origin, maxPoints: limit, into: &record) ? [61] : [33]) + record.output.bytes
    case UInt8(ascii: "n"):
        var at = 0
        guard let value = LoomNumberText.read(bytes, at: &at) else { return [33] }
        output.double(value)
        output.text("\(at)")
    case UInt8(ascii: "a"):
        let start = (x: input.double(), y: input.double()), radii = (x: input.double(), y: input.double())
        let rotation = input.double(), end = (x: input.double(), y: input.double()), flags = input.u8()
        LoomPathData.emitArc(from: start, radii: radii, rotation: rotation, large: flags & 1 != 0, sweep: flags & 2 != 0, to: end) { segment in
            switch segment {
            case let .line(x, y): for value in [x, y] { output.double(value) }
            case let .cubic(a, b, c, d, x, y, continues):
                for value in [a, b, c, d, x, y] { output.double(value) }
                output.text(continues ? "+" : ".")
            }
        }
    case UInt8(ascii: "f"):
        let box = CGRect(x: input.double(), y: input.double(), width: input.double(), height: input.double())
        output.transform(LoomPathPlacement.fit(box, in: CGSize(width: input.double(), height: input.double())))
    case UInt8(ascii: "w"):
        let limits = limits(&input), vector = LoomVector(content(&input))
        output.line("\(vector.digest) \(vector.content.validate(limits) ?? "right")")
        output.bytes += vector.encoded()
    case UInt8(ascii: "v"):
        let limits = limits(&input)
        do { describe(try LoomVector.decode(input.rest(), limits: limits), &output) } catch { return Array("!\(error)".utf8) }
    case UInt8(ascii: "t"):
        var spec = LoomTextPathSpec(.record([:]))!
        let box = CGRect(x: input.double(), y: input.double(), width: input.double(), height: input.double())
        if input.u8() == 0 { spec.rect = box }
        (spec.radius, spec.offset, spec.speed, spec.inset, spec.copies) = (input.double(), input.double(), input.double(), input.double(), Int(input.i32()))
        let animate = input.u8() != 0, carried = input.double()
        let clusters = (0..<input.count()).map { _ in LoomTextPathLayout.ClusterSpec(distance: input.double(), copy: Int(input.i32())) }
        var state = LoomTextPathLayout.State()
        let plan = state.place(spec: spec, bounds: box, animate: animate, carried: carried, now: 0, clusters: clusters)!
        output.double(plan.carried)
        for place in plan.placements { for value in [place.point.x, place.point.y, place.angle] { output.double(value) } }
        if let animation = plan.animation {
            output.line("\(animation.steps)")
            output.double(animation.duration)
            for (step, point) in animation.points.enumerated() { for value in [point.x, point.y, animation.angles[step]] { output.double(value) } }
            for offset in animation.timeOffsets { output.double(offset) }
        }
    case UInt8(ascii: "g"):
        let lines = Int(input.i32()), height = input.double(), origin = CGPoint(x: input.double(), y: input.double()), centered = input.u8() != 0
        let copies = Int(input.i32()), tracking = input.double()
        var pens: [LoomTextPathLayout.PenKey: LoomTextPathLayout.Pen] = [:]
        for _ in 0..<input.count() {
            pens[.init(line: Int(input.i32()), location: Int(input.i32()))] = .init(x: input.double(), advance: input.double(), lineStart: input.double())
        }
        let glyphs = (0..<input.count()).map { _ in
            LoomTextPathLayout.GlyphInput(line: Int(input.i32()), location: Int(input.i32()), frame: CGRect(x: input.double(), y: input.double(), width: input.double(), height: input.double()),
                                          origin: CGPoint(x: input.double(), y: input.double()))
        }
        for layout in LoomTextPathLayout.clusterLayouts(lineCount: lines, boxHeight: height, atlasOrigin: origin, pens: pens, glyphs: glyphs, centered: centered, copies: copies, tracking: tracking) {
            output.line("\(layout.glyphIndex) \(layout.copy)")
            for value in [layout.center.x, layout.center.y, layout.anchorPoint.x, layout.anchorPoint.y, layout.distance] { output.double(value) }
        }
    case UInt8(ascii: "k"):
        let values = (0..<23).map { _ in input.double() }
        let rects = [0, 4].map { CGRect(x: values[$0], y: values[$0 + 1], width: values[$0 + 2], height: values[$0 + 3]) }
        let points = [8, 10, 12].map { CGPoint(x: values[$0], y: values[$0 + 1]) }
        let matrix = LoomPlanarMatrix(m11: values[14], m12: values[15], m14: values[16], m21: values[17], m22: values[18], m24: values[19], m41: values[20], m42: values[21], m44: values[22])
        let turned = LoomKeyframeGeometryMath.conjugated(matrix, pivot: points[1], scaleX: points[2].x, scaleY: points[2].y)
        for value in [turned.m11, turned.m12, turned.m14, turned.m21, turned.m22, turned.m24, turned.m41, turned.m42, turned.m44] { output.double(value) }
        for matrix in [matrix, turned] {
            let polygon = LoomKeyframeGeometryMath.polygon(rects[0], bounds: rects[1], anchor: points[0], matrix: matrix)
            output.line("\(polygon.count)")
            for point in polygon + [LoomKeyframeGeometryMath.maxVertices, 3].flatMap({ LoomKeyframeGeometryMath.paddedVertices(polygon, origin: rects[1].origin, limit: $0) }) { output.double(point.x); output.double(point.y) }
        }
    case UInt8(ascii: "l"):
        do {
            let table = try LoomVectorTable(bytes: bytes, limits: .untrusted)
            output.line("\(table.count) \(table.names)")
            for name in table.names + ["K", "\u{212a}", "k", "", "\u{feff}a", "a\u{301}", "Å"] {
                output.line("\(name) \(table.contains(name)) \(table.scaling(named: name).map { "\($0.rawValue)" } ?? "-")")
                if let vector = table.vector(named: name) { describe(vector, &output) }
            }
        } catch { return Array("!\(error)".utf8) }
    case UInt8(ascii: "e"):
        let vectors = (0..<9).map { size -> LoomVector in
            var content = VectorContent()
            content.dashes = (0..<size).map { Float($0) }
            return LoomVector(content)
        }
        let entries = (0..<input.count()).map { _ in
            LoomVectorTable.Entry(name: input.text(Int(input.u8())), vector: vectors[0], scaling: input.u8() == 0 ? .vector : .raster).with(vectors[Int(input.u8())])
        }
        do { output.bytes += try LoomVectorTable.encode(entries) } catch { return Array("!\(error)".utf8) }
    default: fatalError("unknown case \(kind)")
    }
    return output.bytes
}

extension LoomVectorTable.Entry {
    func with(_ vector: LoomVector) -> Self {
        var entry = self
        entry.vector = vector
        return entry
    }
}

@main
struct Reference {
    static func main() throws {
        var cases = Input(bytes: [UInt8](try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))), output = Output()
        while cases.at < cases.bytes.count {
            let kind = cases.u8(), result = answer(kind, cases.take(cases.count()))
            output.u32(UInt32(result.count))
            output.bytes += result
        }
        try Data(output.bytes).write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
    }
}
