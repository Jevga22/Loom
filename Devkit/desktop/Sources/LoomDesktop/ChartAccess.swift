import Foundation
import LoomCore

enum ChartStep {
    case period(ChartAccessibility.Period)
    case page(Int)
    case series(Int)
}

extension ChartAccessibility {
    init(_ e: Element) {
        switch e.kind {
        case .chartPreview: self.init(range: ChartState.of(e).range)
        case .chartLegend:
            let legend = ChartLegend.of(e).state
            self.init(series: legend.series, visible: legend.visibleMask)
        default:
            let chart = ChartState.of(e)
            self.init(options: chart.options, type: chart.shownType, seriesCount: chart.data.series.count)
        }
    }
}

extension ChartState {
    func range(after step: ChartStep) -> ClosedRange<Double>? {
        switch step {
        case let .period(period): return period.range(from: range, minRange: options.minRange)
        case let .page(offset):
            let pages = Int((1 / (range.upperBound - range.lowerBound)).rounded())
            return ChartPreviewInteraction.adjacentPage(of: range, offset: offset, count: pages)
        case .series: return nil
        }
    }
}

extension Screen {
    func chartSteps(_ e: Element) -> [(name: String, step: ChartStep)] {
        guard !e.style.disabled else { return [] }
        func localized(_ key: String, _ fallback: String) -> String {
            let text = runtime.environment?.localized(key) ?? key
            return text == key ? fallback : text
        }
        switch e.kind {
        case .chartPreview where ChartState.of(e).zoom != nil:
            return [(localized("VoiceOver.Common.Previous", "Previous"), .page(-1)), (localized("VoiceOver.Common.Next", "Next"), .page(1))]
        case .chartPreview: return ChartAccessibility.Period.allCases.map { ($0.name, .period($0)) }
        case .chartLegend: return ChartLegend.of(e).state.series.enumerated().map { ($0.element.name, .series($0.offset)) }
        default: return []
        }
    }
}
