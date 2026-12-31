public struct LoomShaderSpec {
    public var name = "", animated = false, fill = false, still = false
    public var clock: Value = .null, textures: Value = .null
    public var place: String?, fps: Double = 0

    public init(_ value: Value) {
        switch value {
        case let .string(text): name = text
        case let .record(fields):
            name = fields["value"]?.asString ?? ""
            animated = fields["animated"]?.isTruthy ?? false
            fill = fields["fill"]?.isTruthy ?? false
            place = fields["place"]?.asString
            still = fields["still"]?.isTruthy ?? false
            clock = fields["clock"] ?? .null
            fps = fields["fps"]?.asDouble ?? 0
            textures = fields["textures"] ?? .null
        default: break
        }
    }

    public var clampedFps: Double { fps.isFinite ? max(0, min(240, fps)) : 0 }

    public static func seconds(from elapsed: Double, still: Bool, moving: Bool) -> Float {
        still && !moving ? 0 : Float(elapsed.truncatingRemainder(dividingBy: 3600))
    }
}
