#if LOOM_PORTABLE
import LoomCore
import LoomGeometry

@_spi(LoomDesktop) public protocol LoomDesktopGlassPressSurface: AnyObject {
    func canPressGlass(_ element: Element) -> Bool
    func pressGlass(_ element: Element, transform: LoomTransform3D?, timing: LoomCurve?) -> Bool
    func pressedGlassFrame(of element: Element) -> CGRect?
    func cancelExternalGlassPresses()
}
#endif
