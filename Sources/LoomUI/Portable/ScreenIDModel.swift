import Foundation

public enum LoomScreenID {
    public static func isValid(_ id: String) -> Bool {
        !id.isEmpty && id.count <= 96 && !id.contains("..") && !id.hasPrefix(".") && id != "components" && !id.hasSuffix(".default") && id.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "." || $0 == "_" || $0 == "-") }
    }
}
