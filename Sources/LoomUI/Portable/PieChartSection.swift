import Foundation
import LoomCore

struct PieChartArc: Equatable {
    let center: CGPoint
    let radius: CGFloat
    let start: CGFloat
    let end: CGFloat

    var reversed: Bool { end < start }
}

extension PieChartLayout {
    func ring(_ sector: PieChartSector) -> [PieChartArc] {
        [PieChartArc(center: center, radius: sector.radius, start: sector.start, end: sector.end),
         PieChartArc(center: center, radius: innerRadius, start: sector.end, end: sector.start)]
    }

    func wedge(_ sector: PieChartSector) -> PieChartArc {
        PieChartArc(center: center, radius: sector.radius, start: sector.start, end: sector.end)
    }
}

struct PieChartSectionState<Color: Equatable, Picture: AnyObject> {
    struct Outline: Equatable {
        let sector: PieChartSector
        let inner: CGFloat
        let strokeWidth: CGFloat
        let color: Color
        let stroke: Color
        let scale: CGFloat

        static func == (a: Self, b: Self) -> Bool {
            a.sector.start == b.sector.start && a.sector.end == b.sector.end && a.sector.radius == b.sector.radius && a.inner == b.inner
                && a.strokeWidth == b.strokeWidth && a.color == b.color && a.stroke == b.stroke && a.scale == b.scale
        }
    }

    struct Label: Equatable {
        let text: String
        let fontSize: CGFloat
        let color: Color
        let scale: CGFloat
    }

    enum Redraw { case nothing, contents, outline }
    enum ParticleChange { case keep, remove, show }

    private(set) var outline: Outline?
    private var color: Color?
    private(set) var label: Label?
    private var picture: Picture?
    private var pictureScale: CGFloat?

    mutating func redraw(_ next: Outline, force: Bool) -> Redraw {
        guard outline != next else { return force ? .contents : .nothing }
        outline = next
        return .outline
    }

    mutating func recolors(_ next: Color) -> Bool {
        guard color != next else { return false }
        color = next
        return true
    }

    mutating func redrawsLabel(_ next: Label) -> Bool {
        guard label != next else { return false }
        label = next
        return true
    }

    mutating func showParticles(_ next: Picture?, scale: CGFloat) -> ParticleChange {
        guard picture !== next || next != nil && pictureScale != scale else { return .keep }
        picture = next
        pictureScale = scale
        return next == nil ? .remove : .show
    }
}
