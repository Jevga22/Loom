import LoomCore

struct LoomShaderInstance: Equatable {
    let cell: Int
    var glyph: String?
}

@_spi(LoomDesktop) public struct LoomAtlasCell: Equatable {
    public var uv: [Float]
    public var size: (Float, Float)
    public var offset: (Float, Float)

    public init(uv: [Float], size: (Float, Float), offset: (Float, Float)) {
        self.uv = uv
        self.size = size
        self.offset = offset
    }

    public static func == (a: LoomAtlasCell, b: LoomAtlasCell) -> Bool {
        a.uv == b.uv && a.size == b.size && a.offset == b.offset
    }

    var floats: [Float] { uv + [size.0, size.1, offset.0, offset.1] }
}

@_spi(LoomDesktop) public class LoomShaderAtlas {
    public final var columns = 1
    public final var rows = 1
    public final var glyphCells: [String: LoomAtlasCell] = [:]
    public final var orderedCells: [LoomAtlasCell] = []

    public init() {}

    public convenience init(_ grid: LoomShaderInstanceGrid) {
        self.init()
        columns = grid.columns
        rows = grid.rows
    }

    public final func cell(index: Int, glyph: String?) -> LoomAtlasCell? {
        if let glyph { return glyphCells[glyph] }
        if !orderedCells.isEmpty { return index < orderedCells.count ? orderedCells[index] : nil }
        guard columns > 1 || rows > 1, let grid = LoomShaderInstanceGrid(columns: columns, rows: rows) else { return nil }
        let rect = grid.rect(at: index)
        return LoomAtlasCell(uv: [rect.x, rect.y, rect.z, rect.w], size: (0, 0), offset: (0, 0))
    }
}
