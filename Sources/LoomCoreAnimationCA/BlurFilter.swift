import CoreImage

public enum LoomBlurFilter {
    public static let keyPath = "filters.gaussianBlur.inputRadius"

    private static let factory: (NSObjectProtocol, Selector)? = {
        guard let type = NSClassFromString("CAFilter"), let cls = type as AnyObject as? NSObjectProtocol else { return nil }
        for name in ["filterWithType:", "filterWithName:"] {
            let selector = NSSelectorFromString(name)
            if cls.responds(to: selector) { return (cls, selector) }
        }
        return nil
    }()

    public static func make(_ radius: CGFloat) -> NSObject {
        if let (cls, selector) = factory, let f = cls.perform(selector, with: "gaussianBlur")?.takeUnretainedValue() as? NSObject {
            f.setValue(NSNumber(value: Double(radius)), forKey: "inputRadius")
            return f
        }
        let f = CIFilter(name: "CIGaussianBlur", parameters: [kCIInputRadiusKey: radius])!
        f.name = "gaussianBlur"
        return f
    }
}
