import Foundation

struct ModalMorphOrigin<Image, Corners, Live> {
    struct Shape {
        let rect: CGRect
        let radius: CGFloat
        let corners: Corners
    }

    struct Control {
        let live: (() -> Live?)?
        let shape: () -> Shape
    }

    typealias Landing = (shape: Shape, image: Image?, live: Live?)

    private var image: Image?
    private var shape: Shape?

    mutating func opened(from shape: Shape?, image: Image?) {
        (self.shape, self.image) = (shape, image)
    }

    func landing(on control: Control?, container: CGRect) -> Landing? {
        guard let control else {
            guard let shape, let image else { return nil }
            return (shape: shape, image: image, live: nil)
        }
        guard let landing = control.live else { return (shape: control.shape(), image: image, live: nil) }
        guard container.width >= 1, container.height >= 1, let live = landing() else { return nil }
        return (shape: control.shape(), image: nil, live: live)
    }
}
