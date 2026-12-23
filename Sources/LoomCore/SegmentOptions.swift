import Foundation

public struct LoomSegmentOption: Equatable {
    public let id: String
    public let title: String
    public let icons: [String]

    public static func read(_ value: Value) -> [LoomSegmentOption] {
        let values: [Value] = value.asList ?? []
        return values.enumerated().map { index, option in
            if case let .record(fields) = option,
               let id = fields["id"]?.asString, let title = fields["title"]?.asString {
                return LoomSegmentOption(id: id, title: title, icons: icons(fields))
            }
            return LoomSegmentOption(id: String(index), title: option.text, icons: [])
        }
    }

    private static func icons(_ fields: LoomRecord) -> [String] {
        if let list = fields["icons"]?.asList {
            return list.compactMap { $0.asString }.filter { !$0.isEmpty }
        }
        guard let icon = fields["icon"]?.asString, !icon.isEmpty else { return [] }
        return [icon]
    }
}
