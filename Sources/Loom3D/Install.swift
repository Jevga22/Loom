import Foundation
import LoomCore
import LoomUI

public extension Loom3D {
    private static var installed = false

    static func install() {
        guard !installed else { return }
        installed = true
        LoomPlugins.sceneModel = { name, complete in
            if let data = ModelLibrary.payload(name) { return complete(data) }
            guard let load = Loom3D.modelLoader else { return complete(nil) }
            load(name, complete)
        }
        for f in LoomStandardLibrary.g3d.functions {
            let name = f.name
            switch f.kind {
            case .action:
                LoomStandardLibrary.pluginActions[name] = { args, call in
                    guard let view = call.origin as? LoomView, view.runtime.document.uses(.scene3d) else { return }
                    _ = view.sceneCall(name, args, true)
                }
            default:
                LoomStandardLibrary.scopedPluginQueries[name] = { args, origin in
                    guard let view = origin as? LoomView, view.runtime.document.uses(.scene3d) else { return .null }
                    return name == "g3d.time" ? .double(view.pageSceneTime) : view.sceneCall(name, args, false) ?? .null
                }
            }
        }
    }
}
