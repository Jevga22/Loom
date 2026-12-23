import CLoomHost
import Foundation
import LoomCore
import LoomGeometry

struct SpinnerSegment: Equatable {
    var start: CGPoint
    var end: CGPoint
    var width: Double
    var alpha: Double
}

enum DesktopSpinner {
    static func phase(at time: Double) -> Int {
        let steps = Int((time / SpinnerDrawing.stepInterval).rounded(.down))
        return (steps % SpinnerDrawing.finCount + SpinnerDrawing.finCount) % SpinnerDrawing.finCount
    }

    static func wake(at time: Double) -> Double {
        let step = SpinnerDrawing.stepInterval
        return max(0.001, (time / step).rounded(.down) * step + step - time)
    }

    static func colorRef(_ e: Element) -> ColorRef? {
        e.style.foreground ?? e.style.tint
    }

    static func segments(in rect: CGRect, at time: Double) -> [SpinnerSegment] {
        let geometry = SpinnerDrawing.geometry(for: LoomSize(width: rect.width, height: rect.height))
        guard geometry.lineWidth > 0, geometry.finStart != geometry.finEnd else { return [] }
        let phase = phase(at: time), center = CGPoint(x: rect.minX + geometry.center.x, y: rect.minY + geometry.center.y)
        return (0..<SpinnerDrawing.finCount).map { fin in
            let angle = SpinnerDrawing.stepAngle * CGFloat(fin)
            let start = rotated(geometry.finStart, angle), end = rotated(geometry.finEnd, angle)
            let alpha = max(SpinnerDrawing.alpha(at: SpinnerDrawing.finCount - fin, phase: phase), SpinnerDrawing.stoppedAlpha)
            return SpinnerSegment(start: CGPoint(x: center.x + start.x, y: center.y + start.y),
                                  end: CGPoint(x: center.x + end.x, y: center.y + end.y),
                                  width: Double(geometry.lineWidth), alpha: Double(alpha))
        }
    }

    private static func rotated(_ point: LoomPoint, _ angle: CGFloat) -> LoomPoint {
        let cosine = cos(angle), sine = sin(angle)
        return LoomPoint(x: point.x * cosine - point.y * sine, y: point.x * sine + point.y * cosine)
    }
}

extension Painter {
    func spinnerFins(_ c: Canvas, _ rect: CGRect, _ ink: Ink) {
        let segments = DesktopSpinner.segments(in: rect, at: time)
        guard !segments.isEmpty else { return }
        for segment in segments {
            loom_path_begin()
            c.move(Double(segment.start.x), Double(segment.start.y))
            c.line(Double(segment.end.x), Double(segment.end.y))
            loom_path_stroke(ink.faded(c.alpha * segment.alpha).packed, Float(segment.width * c.t.magnitude), 1, 1)
        }
        again(DesktopSpinner.wake(at: time))
    }
}
