import Foundation

struct LoomCaptureHintPlan: Equatable {
    let frame: CGRect
    let label: CGRect

    init(text measured: CGSize, width: CGFloat, top: CGFloat) {
        let text = CGSize(width: measured.width.rounded(.up), height: measured.height.rounded(.up))
        let size = CGSize(width: min(width - 16, text.width + 24), height: text.height + 10)
        frame = CGRect(x: ((width - size.width) / 2).rounded(.down), y: top + 10, width: size.width, height: size.height)
        label = CGRect(x: ((size.width - text.width) / 2).rounded(.down), y: ((size.height - text.height) / 2).rounded(.down), width: text.width, height: text.height)
    }
}
