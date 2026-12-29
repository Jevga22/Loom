#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomGeometry

public protocol LoomContextPictureBackend: LoomPictureBackend {
    func image(of text: LoomHostTextLayout, in frame: CGRect, scale: CGFloat) -> LoomPixelImage?
    func image(of ink: LoomInkScene, region: CGRect, scale: CGFloat) -> LoomPixelImage?
}

final class LoomContextTexts {
    private struct Key: Hashable {
        let label: LoomCoreTextBackend.Label
        let width: CGFloat
        let scale: CGFloat
    }

    typealias Picture = (image: LoomPixelImage, frame: CGRect)

    private static let margin: CGFloat = 2
    private static let kept = 512

    private var pictures: [Key: Picture] = [:]

    func picture(of label: LoomCoreTextBackend.Label, width: CGFloat, scale: CGFloat) -> Picture? {
        guard label.length > 0 else { return nil }
        let key = Key(label: label, width: width, scale: scale)
        if let known = pictures[key] { return known }
        guard let picture = label.layout(width: width).flatMap({ Self.picture(of: $0, scale: scale) }) else { return nil }
        if pictures.count >= Self.kept { pictures = [:] }
        pictures[key] = picture
        return picture
    }

    static func picture(of layout: LoomHostTextLayout, scale: CGFloat) -> Picture? {
        guard let backend = LoomPictureBackends.current as? LoomContextPictureBackend, layout.size.width > 0 else { return nil }
        let margin = Self.margin
        let columns = ((layout.size.width + margin * 2) * scale).rounded(.up)
        let rows = ((layout.size.height + margin * 2) * scale).rounded(.up)
        let frame = CGRect(x: -margin, y: -margin, width: columns / scale, height: rows / scale)
        return backend.image(of: layout, in: frame, scale: scale).map { ($0, frame) }
    }
}
#endif
