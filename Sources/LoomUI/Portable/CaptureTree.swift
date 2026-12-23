import Foundation
import LoomCore

protocol LoomCaptureLayer: AnyObject {
    associatedtype Related
    var superlayer: Related? { get }
    var mask: Related? { get set }
    var sublayers: [Related]? { get }
    var isHidden: Bool { get }
    var bounds: CGRect { get }
    var masksToBounds: Bool { get }
    func convert(_ rect: CGRect, from layer: Related?) -> CGRect
    func addSublayer(_ layer: Related)
}

final class LoomCaptureLimit<Layer: LoomCaptureLayer> where Layer.Related == Layer {
    static var reach: CGFloat { LoomCaptureTraversal.reach }
    let stop: Layer
    var state: LoomCaptureTraversal
    var copied: Int { state.copied }

    init(stop: Layer, skipped: Set<ObjectIdentifier>, clip: CGRect? = nil) {
        self.stop = stop
        var up = stop.superlayer
        var chain = Set<ObjectIdentifier>()
        while let layer = up {
            chain.insert(ObjectIdentifier(layer))
            up = layer.superlayer
        }
        state = LoomCaptureTraversal(stop: ObjectIdentifier(stop), skipped: skipped, ancestors: chain, clip: clip)
    }

    func excludes(_ child: Layer, in parent: Layer, clip: CGRect?) -> (skip: Bool, clip: CGRect?) {
        let local = clip.map { child.convert($0, from: parent) }
        return state.excludes(
            id: ObjectIdentifier(child),
            isHidden: child.isHidden,
            bounds: child.bounds,
            masksToBounds: child.masksToBounds,
            hasSublayers: child.sublayers?.isEmpty == false,
            localClip: local
        )
    }
}

final class LoomCaptureTree<Layer: LoomCaptureLayer, Properties> where Layer.Related == Layer {
    private let properties: Properties
    private let mask: LoomCaptureTree?
    private var sublayers: [LoomCaptureTree] = []

    init?(_ layer: Layer, limit: LoomCaptureLimit<Layer>?, read: (Layer) -> Properties?) {
        guard let properties = read(layer) else { return nil }
        self.properties = properties
        mask = layer.mask.flatMap { LoomCaptureTree($0, limit: nil, read: read) }
        guard let limit else {
            sublayers = (layer.sublayers ?? []).compactMap { $0.isHidden ? nil : LoomCaptureTree($0, limit: nil, read: read) }
            return
        }
        limit.state.recordCopied()
        let clip = limit.state.clip
        for child in layer.sublayers ?? [] {
            if limit.state.shouldStop(at: ObjectIdentifier(child)) { break }
            let check = limit.excludes(child, in: layer, clip: clip)
            if check.skip { continue }
            limit.state.clip = check.clip
            if let made = LoomCaptureTree(child, limit: limit, read: read) { sublayers.append(made) }
            limit.state.clip = clip
        }
    }

    func make(_ restore: (Properties) -> Layer) -> Layer {
        let layer = restore(properties)
        layer.mask = mask?.make(restore)
        for child in sublayers { layer.addSublayer(child.make(restore)) }
        return layer
    }
}
