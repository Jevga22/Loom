public extension Element {
    var isInteractive: Bool {
        if style.disabled && style.onTap == nil { return false }
        switch kind {
        case .toggle: return style.binding != nil || style.onTap != nil || style.onChange != nil
        case .slider: return style.binding != nil || style.onChange != nil
        case .stepSlider: return !style.disabled && (style.binding != nil || style.onChange != nil)
        case .pieChart: return true
        case .segments, .chart, .chartPreview, .chartLegend, .button: return !style.disabled
        default: return style.onTap != nil || style.onLongPress != nil
        }
    }
}
