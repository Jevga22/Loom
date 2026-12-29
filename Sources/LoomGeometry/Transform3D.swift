import CLoomBridge
import Foundation

public struct LoomTransform3D: Equatable, Sendable {
    public var m11: CGFloat, m12: CGFloat, m13: CGFloat, m14: CGFloat
    public var m21: CGFloat, m22: CGFloat, m23: CGFloat, m24: CGFloat
    public var m31: CGFloat, m32: CGFloat, m33: CGFloat, m34: CGFloat
    public var m41: CGFloat, m42: CGFloat, m43: CGFloat, m44: CGFloat

    public init(
        m11: CGFloat, m12: CGFloat, m13: CGFloat, m14: CGFloat,
        m21: CGFloat, m22: CGFloat, m23: CGFloat, m24: CGFloat,
        m31: CGFloat, m32: CGFloat, m33: CGFloat, m34: CGFloat,
        m41: CGFloat, m42: CGFloat, m43: CGFloat, m44: CGFloat
    ) {
        self.m11 = m11; self.m12 = m12; self.m13 = m13; self.m14 = m14
        self.m21 = m21; self.m22 = m22; self.m23 = m23; self.m24 = m24
        self.m31 = m31; self.m32 = m32; self.m33 = m33; self.m34 = m34
        self.m41 = m41; self.m42 = m42; self.m43 = m43; self.m44 = m44
    }

    public init() {
        self.init(m11: 1, m12: 0, m13: 0, m14: 0, m21: 0, m22: 1, m23: 0, m24: 0, m31: 0, m32: 0, m33: 1, m34: 0, m41: 0, m42: 0, m43: 0, m44: 1)
    }

    public static let identity = LoomTransform3D()

    public var isIdentity: Bool { self == .identity }

    public init(affine m: LoomTransform) {
        self.init(m11: m.a, m12: m.b, m13: 0, m14: 0, m21: m.c, m22: m.d, m23: 0, m24: 0, m31: 0, m32: 0, m33: 1, m34: 0, m41: m.tx, m42: m.ty, m43: 0, m44: 1)
    }

    package var matrix: LoomTransformMatrix {
        LoomTransformMatrix(elements: (m11, m12, m13, m14, m21, m22, m23, m24, m31, m32, m33, m34, m41, m42, m43, m44))
    }

    private init(_ matrix: LoomTransformMatrix) {
        let m = matrix.elements
        self.init(m11: m.0, m12: m.1, m13: m.2, m14: m.3, m21: m.4, m22: m.5, m23: m.6, m24: m.7,
                  m31: m.8, m32: m.9, m33: m.10, m34: m.11, m41: m.12, m42: m.13, m43: m.14, m44: m.15)
    }

    public init(rotationAngle angle: CGFloat, x: CGFloat, y: CGFloat, z: CGFloat) {
        self.init(loom_matrix_rotation(angle, x, y, z))
    }

    public func interpolated(to b: LoomTransform3D, by k: CGFloat) -> LoomTransform3D {
        Self(loom_matrix_mix(matrix, b.matrix, k))
    }

    public func concatenating(_ b: LoomTransform3D) -> LoomTransform3D {
        Self(loom_matrix_concat(matrix, b.matrix))
    }

    public func translatedBy(x: CGFloat, y: CGFloat, z: CGFloat) -> LoomTransform3D {
        Self(loom_matrix_translate(matrix, x, y, z))
    }

    public func scaledBy(x: CGFloat, y: CGFloat, z: CGFloat) -> LoomTransform3D {
        Self(loom_matrix_scale(matrix, x, y, z))
    }

    public func rotatedBy(angle: CGFloat, x: CGFloat, y: CGFloat, z: CGFloat) -> LoomTransform3D {
        Self(loom_matrix_rotate(matrix, angle, x, y, z))
    }
}

#if !canImport(QuartzCore)
public typealias CATransform3D = LoomTransform3D

public let CATransform3DIdentity = LoomTransform3D.identity

public func CATransform3DIsIdentity(_ t: CATransform3D) -> Bool { t.isIdentity }

public func CATransform3DConcat(_ a: CATransform3D, _ b: CATransform3D) -> CATransform3D { a.concatenating(b) }

public func CATransform3DTranslate(_ t: CATransform3D, _ tx: CGFloat, _ ty: CGFloat, _ tz: CGFloat) -> CATransform3D {
    t.translatedBy(x: tx, y: ty, z: tz)
}

public func CATransform3DScale(_ t: CATransform3D, _ sx: CGFloat, _ sy: CGFloat, _ sz: CGFloat) -> CATransform3D {
    t.scaledBy(x: sx, y: sy, z: sz)
}

public func CATransform3DRotate(_ t: CATransform3D, _ angle: CGFloat, _ x: CGFloat, _ y: CGFloat, _ z: CGFloat) -> CATransform3D {
    t.rotatedBy(angle: angle, x: x, y: y, z: z)
}

public func CATransform3DMakeAffineTransform(_ m: CGAffineTransform) -> CATransform3D { LoomTransform3D(affine: m) }
#endif
