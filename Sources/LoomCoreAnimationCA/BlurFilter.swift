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

public enum LoomAlphaFilter {
    public static func morphology(_ radius: CGFloat) -> NSObject? {
        CIFilter(name: radius < 0 ? "CIMorphologyMinimum" : "CIMorphologyMaximum", parameters: [kCIInputRadiusKey: abs(radius)])
    }

    public static func blur(_ radius: CGFloat) -> NSObject? {
        CIFilter(name: "CIGaussianBlur", parameters: [kCIInputRadiusKey: radius])
    }

    public static func matrix(gain: CGFloat, bias: CGFloat, red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0) -> NSObject? {
        let zero = CIVector(x: 0, y: 0, z: 0, w: 0)
        return CIFilter(name: "CIColorMatrix", parameters: [
            "inputRVector": zero, "inputGVector": zero, "inputBVector": zero,
            "inputAVector": CIVector(x: 0, y: 0, z: 0, w: gain), "inputBiasVector": CIVector(x: red, y: green, z: blue, w: bias)
        ])
    }

    public static func clamp() -> NSObject? { CIFilter(name: "CIColorClamp") }
}
