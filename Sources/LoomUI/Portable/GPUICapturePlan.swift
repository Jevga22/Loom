import Foundation

public enum GPUICapturePlan {
    public static let minOpacity: Float = 0.001
    public static let maxDepth = 60

    public struct PixelSize: Equatable {
        public let width: Int
        public let height: Int
    }

    public struct DescriptionInput: Equatable {
        public let depth: Int
        public let typeName: String
        public let ownerName: String?
        public let frame: CGRect
        public let kind: String
        public let backgroundHex: UInt32?
        public let contentsDescription: String?
        public let clips: Bool
        public let maskTypeName: String?
        public let flipped: Bool
        public let filtersText: String?
        public let blendText: String?
        public let cornerRadius: CGFloat
        public let opacity: Float
        public let zPosition: CGFloat
        public let animationKeys: [String]?

        public init(depth: Int, typeName: String, ownerName: String?, frame: CGRect, kind: String, backgroundHex: UInt32?, contentsDescription: String?, clips: Bool, maskTypeName: String?, flipped: Bool, filtersText: String?, blendText: String?, cornerRadius: CGFloat, opacity: Float, zPosition: CGFloat, animationKeys: [String]?) {
            self.depth = depth
            self.typeName = typeName
            self.ownerName = ownerName
            self.frame = frame
            self.kind = kind
            self.backgroundHex = backgroundHex
            self.contentsDescription = contentsDescription
            self.clips = clips
            self.maskTypeName = maskTypeName
            self.flipped = flipped
            self.filtersText = filtersText
            self.blendText = blendText
            self.cornerRadius = cornerRadius
            self.opacity = opacity
            self.zPosition = zPosition
            self.animationKeys = animationKeys
        }
    }

    public static func pixelSize(for size: CGSize, scale: CGFloat) -> PixelSize {
        PixelSize(width: Int((size.width * scale).rounded()), height: Int((size.height * scale).rounded()))
    }

    public static func compositionFrame(windowSize: CGSize, boundsSize: CGSize) -> CGRect {
        CGRect(x: 0, y: 0, width: windowSize.width, height: max(windowSize.height, boundsSize.height))
    }

    public static func isValidMirrorPayload(byteCount: Int, width: Int, height: Int) -> Bool {
        guard width > 0, height > 0 else { return false }
        let (expected, overflow) = width.multipliedReportingOverflow(by: height)
        guard !overflow else { return false }
        let (bytes, bytesOverflow) = expected.multipliedReportingOverflow(by: 4)
        guard !bytesOverflow else { return false }
        return byteCount == bytes
    }

    public static func shouldDescribe(isHidden: Bool, opacity: Float, depth: Int) -> Bool {
        !isHidden && opacity > minOpacity && depth < maxDepth
    }

    public static func formatDescriptionLine(_ input: DescriptionInput) -> String {
        let owner = input.ownerName.map { " @\($0)" } ?? ""
        let contents = input.contentsDescription.map { " contents=\($0)" } ?? ""
        var marks = (input.clips ? " clips" : "")
            + (input.maskTypeName.map { " mask=\($0)" } ?? "")
            + (input.flipped ? " flipped" : "")
        marks += (input.filtersText.map { " filters=\($0)" } ?? "")
            + (input.blendText.map { " blend=\($0)" } ?? "")
        marks += (input.cornerRadius > 0 ? " r=\(input.cornerRadius)" : "")
            + (input.opacity < 1 ? " a=\(input.opacity)" : "")
            + (input.zPosition != 0 ? " z=\(input.zPosition)" : "")
        let animations = input.animationKeys.map { " anim=\($0.joined(separator: ","))" } ?? ""
        let fill = input.backgroundHex.map { " bg=\(String($0, radix: 16))" } ?? ""
        let f = input.frame
        return String(repeating: " ", count: max(0, input.depth))
            + "\(input.typeName)\(owner) [\(f.minX),\(f.minY) \(f.width)x\(f.height)] \(input.kind)\(fill)\(contents)\(marks)\(animations)"
    }
}
