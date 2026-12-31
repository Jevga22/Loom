public struct LoomShaderPass: Hashable {
    public var name: String?
    public var radius: Float
    public var radiusY: Float
    public var scale: Float
    public var scaleY: Float
    public var extendsEdges: Bool
    public var within: SIMD4<Float>?
    public var linearLight = false

    public init(name: String?, radius: Float, radiusY: Float? = nil, scale: Float, scaleY: Float? = nil, extendsEdges: Bool = false, within: SIMD4<Float>? = nil, linearLight: Bool = false) {
        self.name = name
        self.radius = radius
        self.radiusY = radiusY ?? radius
        self.scale = scale
        self.scaleY = scaleY ?? scale
        self.extendsEdges = extendsEdges || within != nil
        self.within = within
        self.linearLight = linearLight
    }
}
