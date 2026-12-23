import Foundation
import LoomCore

enum GlassProgramDrawing {
    static func draw(frame: GlassProgramFrame, build: (GlassProgramBuilder) -> Bool, encode: (Data) -> Bool, missed: (String) -> Bool) -> Bool {
        let builder = GlassProgramBuilder(frame: frame)
        guard build(builder) else { return missed("the glass has no program") }
        if builder.steps.isEmpty { return true }
        guard let bytes = builder.finish()?.encoded() else { return missed("the program is not valid") }
        return encode(Data(bytes)) || missed("the renderer refused the program")
    }

    static func shape<Path>(path: Path?, rect: CGRect, dark: Bool, group: [(path: Path, rect: CGRect, rounded: MetalGlassElement?)],
                            smoothness: Double, clamp: Double, outline: (Path, CGRect) -> GlassProgramOutline?) -> GlassProgramShape? {
        if let path {
            guard let shape = outline(path, rect) else { return nil }
            return .path(shape, dark: dark)
        }
        guard !group.isEmpty else { return .analytic }
        var members: [GlassProgramMember] = []
        members.reserveCapacity(group.count)
        for member in group {
            if let element = member.rounded {
                members.append(.rounded(element, rect: GlassProgramOutline.list(member.rect)))
            } else {
                guard let shape = outline(member.path, member.rect) else { return nil }
                members.append(.path(shape))
            }
        }
        return .group(members, rect: GlassProgramOutline.list(rect), smoothness: smoothness, clamp: clamp)
    }
}

extension GlassProgramOutline {
    static func list(_ r: CGRect) -> [Double] { [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)] }
}

extension GlassProgramContent {
    init?(bgra: Data, width: Int, height: Int, bytesPerRow: Int, rect: CGRect) {
        guard width > 0, height > 0, width <= bytesPerRow / 4 else { return nil }
        let row = width * 4
        guard bgra.count >= row, height - 1 <= (bgra.count - row) / bytesPerRow else { return nil }
        var bytes: [UInt8]
        if bytesPerRow == row {
            bytes = Array(bgra.prefix(row * height))
        } else {
            bytes = []
            bytes.reserveCapacity(row * height)
            for y in 0..<height {
                let start = bgra.startIndex + y * bytesPerRow
                bytes.append(contentsOf: bgra[start..<(start + row)])
            }
        }
        for i in stride(from: 0, to: bytes.count, by: 4) { bytes.swapAt(i, i + 2) }
        self.init(rgba: bytes, width: width, height: height, rect: GlassProgramOutline.list(rect))
    }
}
