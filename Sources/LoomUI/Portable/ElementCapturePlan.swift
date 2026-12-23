import Foundation
import LoomGeometry

protocol LoomCaptureRenderer: AnyObject {
    associatedtype Canvas: LoomCaptureLayer
    var layer: Canvas? { get set }
    var bounds: CGRect { get set }
    func commitCaptureTransaction()
    func flushCaptureTransaction()
    func beginCaptureFrame()
    func addUpdate(_ rect: CGRect)
    func render()
    func endFrame()
}

extension LoomCaptureRenderer {
    func renderCaptureFrame() {
        beginCaptureFrame()
        addUpdate(bounds)
        render()
        endFrame()
    }

    func submitCapture(_ canvas: Canvas, flushAfterDetach: Bool) {
        layer = canvas
        bounds = canvas.bounds
        commitCaptureTransaction()
        flushCaptureTransaction()
        renderCaptureFrame()
        layer = nil
        if flushAfterDetach { flushCaptureTransaction() }
    }
}

public enum LoomElementCapturePlan {
    public static func canvasFrame(pixelWidth: Int, pixelHeight: Int) -> CGRect {
        CGRect(x: 0, y: 0, width: pixelWidth, height: pixelHeight)
    }

    public static func shouldGenerateMipmaps(mipmapped: Bool, mipmapLevelCount: Int) -> Bool {
        mipmapped && mipmapLevelCount > 1
    }

    public static func drawOriginOffset(bounds: CGRect) -> CGPoint {
        CGPoint(x: -bounds.minX, y: -bounds.minY)
    }

    static func filtersAlpha<Layer: LoomCaptureLayer>(_ layer: Layer, hasMorphology: (Layer) -> Bool) -> Bool where Layer.Related == Layer {
        hasMorphology(layer) || (layer.sublayers ?? []).contains { filtersAlpha($0, hasMorphology: hasMorphology) }
    }
}
