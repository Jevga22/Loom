import Foundation
import LoomCore

extension CALayer: InspectionOutlineLayer {}

extension LoomView {
    @_spi(LoomTools) public static func withSoftwareSnapshot<T>(_ body: () throws -> T) rethrows -> T {
        let glass = (LoomGlassTemplates.available, LoomGlassTemplates.cache)
        let segmentsLens = LoomSegmentsLens.enabled
        (LoomGlassTemplates.available, LoomGlassTemplates.cache) = (false, [:])
        LoomSegmentsLens.enabled = { false }
        defer {
            (LoomGlassTemplates.available, LoomGlassTemplates.cache) = glass
            LoomSegmentsLens.enabled = segmentsLens
        }
        return try body()
    }

    func drawInspectionOutlines(_ groups: [RenderedInspection.Group]) {
        let host = content.sublayers?.first { $0.name == "loom.inspect" } ?? CALayer()
        if host.superlayer == nil {
            host.name = "loom.inspect"
            host.zPosition = 2000
            content.addSublayer(host)
        }
        LoomLayerTransaction.still {
            host.frame = content.bounds
            RenderedInspection.outline(groups, layers: host.sublayers ?? [], frame: renderedFrame) {
                let layer = CALayer()
                layer.borderWidth = 1
                host.addSublayer(layer)
                return layer
            }
        }
    }
}

extension LoomView {
    @_spi(LoomTools) public func automationSelect(_ element: Element, index: Int) -> Bool {
        guard AutomationActionPolicy.canSelect(isSegments: element.kind == .segments, disabled: element.style.disabled, busy: isBusy(element)) else { return false }
        let count = LoomSegmentOption.read(element.style.steps).count
        pickSegment(element, index, changed: index != LoomSegmentSelection.index(of: element.style.value, count: count, overlapping: element.style.overlapping))
        return true
    }

    @_spi(LoomTools) public func automationPinShift(_ element: Element) -> CGFloat {
        var shifts: [CGFloat] = []
        var child = element
        var parent = element.parent
        while let x = parent {
            if let shift = x.pinnedShift(of: child) { shifts.append(shift) }
            child = x
            parent = x.parent
        }
        return AutomationActionPolicy.pinShift(shifts)
    }
}
