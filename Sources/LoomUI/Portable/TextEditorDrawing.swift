import Foundation
import LoomCore

#if LOOM_PORTABLE
package protocol LoomEditorPictureBackend: LoomTextPictureBackend {}

extension TextEditorLines {
    func drawing(in area: CGRect, scale: CGFloat, size: CGSize? = nil, live: Bool = false, showing: NSRange? = nil) -> LoomHostTextLayout? {
        let bounds = used
        guard let editor, !bounds.isNull, storage.length > 0, area.minY < bounds.maxY, area.maxY > bounds.minY else { return nil }
        let size = size ?? CGSize(width: bounds.maxX, height: bounds.maxY)
        if !live, let backend = LoomPictureBackends.current, !(backend is LoomEditorPictureBackend) {
            return shaped(size: size, in: area, scale: scale, showing: showing)
        }
        var layout = LoomHostTextLayout(lines: [], origins: [], size: size, lineHeight: typedHeight,
                                        string: text.string, paletteIdentity: 0, supported: true)?.withFixedColors()
        layout?.editor = (editor.id, live ? nil : editor, area, scale, showing)
        return layout
    }
}
#endif
