pub use super::budget::{Budget, Input as BudgetInput, Pause as RunPause, Stats as RunStats, Usage};
use super::{Body, BodyDef, ShapeDef, V2};

impl Body {
    pub(super) fn definition(&self, position: V2, angle: f32, scale: f32) -> BodyDef {
        BodyDef {
            angle,
            linear_velocity: self.velocity / scale,
            angular_velocity: self.spin,
            linear_damping: self.linear,
            angular_damping: self.angular,
            gravity_scale: self.gravity,
            fixed_rotation: self.fixed || self.platformer.is_some(),
            bullet: self.bullet,
            ..BodyDef::new(self.kind, position)
        }
    }
    pub(super) fn shape(&self, sides: (u32, u32), events: bool) -> ShapeDef {
        ShapeDef {
            density: self.density,
            friction: self.friction,
            restitution: self.restitution,
            rolling_resistance: self.rolling,
            sensor: self.sensor,
            one_way: self.one_way,
            events: self.events && events,
            category: sides.0,
            mask: sides.1,
            ..ShapeDef::default()
        }
    }
}

#[derive(Debug)]
pub struct BodyState {
    pub world: crate::identity::InstanceId,
    pub id: i32,
    pub kind: loom_physics_2d::types::BodyType,
    pub category: u32,
    pub size: [f64; 2],
    pub layout: [f64; 2],
    pub start: [f32; 2],
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub angle: f32,
    pub spin: f32,
    pub scale: f32,
    pub links: usize,
    pub target: Option<i32>,
    pub order: u64,
}

impl crate::display::Scene {
    pub fn body_state(&self, key: crate::identity::InstanceId) -> Option<BodyState> {
        self.simulations
            .lock()
            .ok()?
            .worlds
            .iter()
            .find_map(|(&world, sim)| {
                let member = sim.members.get(&key)?;
                let id = member.id;
                let pair = |p: V2| [p.x, p.y];
                Some(BodyState {
                    world,
                    id,
                    kind: sim.world.body_type(id),
                    category: member.sides.0,
                    size: member.size,
                    layout: member.layout,
                    start: pair(member.start),
                    position: pair(sim.world.position(id)),
                    velocity: pair(sim.world.linear_velocity(id)),
                    angle: sim.world.angle(id),
                    spin: sim.world.angular_velocity(id),
                    scale: sim.config.scale,
                    links: member.links.as_ref().map_or(0, |links| links.len()),
                    target: sim
                        .ties
                        .iter()
                        .find(|t| t.owner == id)
                        .and_then(|t| t.target),
                    order: member.order,
                })
            })
    }
}
