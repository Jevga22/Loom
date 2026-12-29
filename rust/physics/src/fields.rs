use crate::math::V3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Gravity,
    Wind,
    Magnet,
    Drag,
    Buoyancy,
    Vortex,
}

impl FieldKind {
    pub fn from_raw(raw: &str) -> Option<Self> {
        Some(match raw {
            "gravity" => Self::Gravity,
            "wind" => Self::Wind,
            "magnet" => Self::Magnet,
            "drag" => Self::Drag,
            "buoyancy" => Self::Buoyancy,
            "vortex" => Self::Vortex,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub kind: FieldKind,
    pub center: V3,
    pub half: Option<V3>,
    pub radius: f32,
    pub vector: V3,
    pub strength: f32,
    pub mask: u32,
}

impl Field {
    pub fn acceleration(&self, point: V3, velocity: V3, gravity: V3, category: u32) -> V3 {
        if self.mask & category == 0 {
            return V3::ZERO;
        }
        let delta = self.center - point;
        let apart = delta.abs();
        if self.half.is_some_and(|half| apart.x > half.x || apart.y > half.y || apart.z > half.z) {
            return V3::ZERO;
        }
        let squared = delta.len_sq();
        if self.radius > 0. && squared > self.radius * self.radius {
            return V3::ZERO;
        }
        match self.kind {
            FieldKind::Gravity => self.vector - gravity,
            FieldKind::Wind => self.vector * self.strength,
            FieldKind::Drag => velocity * -self.strength.clamp(0., 60.),
            FieldKind::Buoyancy => -gravity * self.strength - velocity * 2.,
            FieldKind::Magnet | FieldKind::Vortex if squared <= 0.000001 => V3::ZERO,
            FieldKind::Magnet => {
                let distance = squared.sqrt();
                delta * (self.strength * self.fade(distance) / distance)
            }
            FieldKind::Vortex => {
                let length = self.vector.len();
                let axis = if length > 0.000001 { self.vector / length } else { V3::new(0., 0., 1.) };
                let swirl = axis.cross(-delta);
                let turn = swirl.len();
                if turn > 0.000001 { swirl * (self.strength * self.fade(squared.sqrt()) / turn) } else { V3::ZERO }
            }
        }
    }

    fn fade(&self, distance: f32) -> f32 {
        if self.radius > 0. { 1. - distance / self.radius } else { 1. }
    }
}

pub fn acceleration(fields: &[Field], point: V3, velocity: V3, gravity: V3, category: u32) -> V3 {
    fields.iter().fold(V3::ZERO, |sum, field| sum + field.acceleration(point, velocity, gravity, category))
}
