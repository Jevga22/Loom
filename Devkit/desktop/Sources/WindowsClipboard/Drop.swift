import CLoomHost
import Foundation

enum WindowsFormat {
    static func path(_ url: URL) -> String? {
        guard url.isFileURL, let parts = URLComponents(url: url, resolvingAgainstBaseURL: true),
              parts.percentEncodedQuery == nil, parts.percentEncodedFragment == nil else { return nil }
        let authority = parts.percentEncodedHost.map { "//" + $0 } ?? ""
        let address = Array(("file:" + authority + parts.percentEncodedPath).utf8)
        var path = [UInt8](repeating: 0, count: address.count)
        let count = loom_file_path(address, address.count, &path, path.count)
        return count > 0 ? String(decoding: path.prefix(count), as: UTF8.self) : nil
    }
}
