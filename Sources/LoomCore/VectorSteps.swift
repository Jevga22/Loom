public struct VectorStepPoints: RandomAccessCollection {
    public let scalars: ArraySlice<Float>

    @inlinable public init(scalars: ArraySlice<Float>) { self.scalars = scalars }

    @inlinable public var startIndex: Int { 0 }
    @inlinable public var endIndex: Int { scalars.count / 2 }

    @inlinable public subscript(index: Int) -> (x: Double, y: Double) {
        let i = scalars.startIndex + index * 2
        return (Double(scalars[i]), Double(scalars[i + 1]))
    }
}

extension VectorContent {
    public func steps(_ node: VectorNode, _ visit: (VectorVerb, VectorStepPoints) -> Void) {
        var next = Int(node.pointStart)
        for i in Int(node.verbStart)..<Int(node.verbStart + node.verbCount) {
            guard verbs.indices.contains(i), let verb = VectorVerb(rawValue: verbs[i]) else { return }
            let end = next + verb.pointCount * 2
            guard end <= points.count else { return }
            visit(verb, VectorStepPoints(scalars: points[next..<end]))
            next = end
        }
    }
}
