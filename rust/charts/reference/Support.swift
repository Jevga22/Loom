import Foundation

enum LoomLocaleFormatters {
    static func calendar(in zone: TimeZone) -> Calendar {
        var calendar = Calendar.current
        calendar.timeZone = zone
        return calendar
    }

    static func formatterZone(_ zone: TimeZone, at date: Date) -> TimeZone {
        #if os(Windows)
        return TimeZone(secondsFromGMT: zone.secondsFromGMT(for: date)) ?? zone
        #else
        return zone
        #endif
    }

    static func templatePattern(_ template: String, locale: Locale) -> String {
        DateFormatter.dateFormat(fromTemplate: template, options: 0, locale: locale) ?? template
    }
}

extension ChartSeries {
    func minMax(in window: Range<Int>) -> (min: Double, max: Double)? {
        let shown = values[window.clamped(to: values.indices)].filter { !$0.isNaN }
        guard let low = shown.min(), let high = shown.max(), low.isFinite, high.isFinite else { return nil }
        return (low, high)
    }
}

public struct LoomRecord: Hashable {
    var fields: [String: Value] = [:]
    subscript(key: String) -> Value? { fields[key] }
    func sameStorage(as other: LoomRecord) -> Bool { false }
}

public enum Value: Hashable {
    case null
    case bool(Bool)
    case double(Double)
    case string(String)
    case list([Value])
    case record(LoomRecord)

    var isNull: Bool { self == .null }
    var isTruthy: Bool {
        switch self {
        case let .bool(value): return value
        case let .double(value): return value != 0
        default: return false
        }
    }
    var asDouble: Double? {
        switch self {
        case let .bool(value): return value ? 1 : 0
        case let .double(value): return value
        case let .string(value): return Double(value)
        default: return nil
        }
    }
    var asInt: Int? { asDouble.flatMap { Int(exactly: $0) } }
    var asString: String? {
        guard case let .string(value) = self else { return nil }
        return value
    }
    var asList: [Value]? {
        guard case let .list(value) = self else { return nil }
        return value
    }
    var text: String { asString ?? "" }
}

public struct ColorRef: Hashable {
    init?(_ value: Value) { return nil }
}

enum LazyEdit {
    static func sameListStorage(_ old: [Value], _ new: [Value]) -> Bool { false }
}

enum PieChartBubble {
    static let tint: ColorRef? = nil
}

public struct ElementStyle {
    var axisX = Value.null, series = Value.null, steps = Value.null, chartOptions = Value.null
    var chartType = "", text = ""
    var borderColor: ColorRef?, foreground: ColorRef?, tint: ColorRef?
    var lineWidth: CGFloat?
}
