#![forbid(unsafe_code)]

use loom_physics_2d::{
    admission::{MAX_WORKERS, WorldDef, valid_vector},
    box_cast::BoxCast,
    geometry::Geometry,
    joints::{JointDef, JointType},
    math::{Transform, V2},
    types::{
        BodyDef,
        BodyType::{Dynamic, Kinematic, Static},
        ShapeDef,
    },
    world::World,
};

struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(0x2545_F491_4F6C_DD1D),
        )
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn int(&mut self, min: i32, max: i32) -> i32 {
        min + (self.next() % ((max - min + 1) as u64)) as i32
    }
    fn chance(&mut self, percent: i32) -> bool {
        self.int(0, 99) < percent
    }
    fn float(&mut self) -> f32 {
        const EXTREMES: [f32; 25] = [
            0.,
            -0.,
            1.,
            -1.,
            0.5,
            1e-7,
            -1e-7,
            1e-30,
            f32::from_bits(1),
            f32::MIN_POSITIVE,
            1e6,
            -1e6,
            1e12,
            -1e12,
            1.1e12,
            1e13,
            -1e20,
            1e30,
            f32::MAX,
            f32::MIN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            -f32::NAN,
            f32::from_bits(0x7fa0_0000),
        ];
        if self.chance(70) {
            ((self.next() % 40_001) as f64 / 1000. - 20.) as f32
        } else {
            EXTREMES[self.int(0, EXTREMES.len() as i32 - 1) as usize]
        }
    }
    fn positive(&mut self) -> f32 {
        if self.chance(80) {
            ((self.next() % 5000 + 1) as f64 / 1000.) as f32
        } else {
            self.float()
        }
    }
    fn vector(&mut self) -> V2 {
        if self.chance(85) {
            V2::new(self.float(), self.float())
        } else {
            let x = self.float();
            V2::new(x, x)
        }
    }
    fn small(&mut self) -> V2 {
        if self.chance(90) {
            V2::new(
                self.int(-50, 50) as f32 / 10.,
                self.int(-50, 50) as f32 / 10.,
            )
        } else {
            self.vector()
        }
    }
    fn point(&mut self) -> V2 {
        if self.chance(80) {
            self.small()
        } else {
            self.vector()
        }
    }
    fn zero_or_float(&mut self) -> f32 {
        if self.chance(80) { 0. } else { self.float() }
    }
    fn id(&mut self, n: usize) -> i32 {
        match self.int(0, 9) {
            0 => -1,
            1 => i32::MAX,
            2 => i32::MIN,
            3 => n as i32 + self.int(0, 3),
            _ => self.int(0, n as i32 + 1),
        }
    }
    fn pick(&mut self, items: &[i32]) -> i32 {
        if !self.chance(70) {
            return self.id(items.len());
        }
        if items.is_empty() {
            return -1;
        }
        let n = items.len() as u64;
        loop {
            let product = self.next() as u128 * n as u128;
            if product as u64 >= n.wrapping_neg() % n {
                return items[(product >> 64) as usize];
            }
        }
    }
    fn geometry(&mut self) -> Geometry {
        match self.int(0, 4) {
            0 => Geometry::Circle {
                center: self.small(),
                radius: self.positive(),
            },
            1 => Geometry::Capsule {
                a: self.small(),
                b: self.small(),
                radius: self.positive(),
            },
            2 => Geometry::Box {
                half_width: self.positive(),
                half_height: self.positive(),
                center: self.small(),
                angle: self.float(),
                radius: self.zero_or_float(),
            },
            3 => {
                let n = if self.chance(90) {
                    self.int(0, 12)
                } else {
                    self.int(0, 400)
                };
                Geometry::Polygon {
                    points: (0..n).map(|_| self.small()).collect(),
                    radius: self.zero_or_float(),
                }
            }
            _ => Geometry::Segment {
                a: self.small(),
                b: self.point(),
            },
        }
    }
    fn joint(&mut self, n: usize) -> JointDef {
        use JointType::*;
        let kind =
            [Distance, Revolute, Weld, Mouse, Motor, Prismatic, Wheel][self.int(0, 6) as usize];
        let mut d = JointDef::new(kind, self.id(n), self.id(n));
        if self.chance(30) {
            d.local_anchor_a = self.vector();
        }
        if self.chance(30) {
            d.local_anchor_b = self.vector();
        }
        if self.chance(20) {
            d.local_axis_a = self.vector();
        }
        if self.chance(20) {
            d.target = self.vector();
        }
        d.reference_angle = self.zero_or_float();
        d.length = self.float();
        d.min_length = self.float();
        if self.chance(30) {
            d.max_length = self.float();
        }
        d.hertz = self.float();
        d.damping_ratio = self.float();
        d.enable_limit = self.chance(30);
        d.lower = self.float();
        d.upper = self.float();
        d.enable_motor = self.chance(30);
        d.motor_speed = self.float();
        d.max_motor_torque = self.float();
        d.max_force = self.float();
        d.max_torque = self.float();
        d.enable_spring = self.chance(30);
        d
    }
}

#[test]
fn random_world_operations_stay_in_bounds() {
    let mut cases = 0;
    let mut created = 0;
    for seed in 0..2500 {
        let mut r = Random::new(seed + 77);
        let mut def = WorldDef {
            gravity: if r.chance(80) {
                V2::new(0., -10.)
            } else {
                r.vector()
            },
            ..WorldDef::default()
        };
        if r.chance(20) {
            def.workers = r.int(-4, 1_000_000) as isize;
        }
        if r.chance(20) {
            def.max_bodies = r.int(-4, 1 << 22) as isize;
        }
        if r.chance(20) {
            def.max_linear_speed = r.float();
        }
        if r.chance(20) {
            def.contact_hertz = r.float();
        }
        let mut w = World::new(def);
        assert!((1..=MAX_WORKERS).contains(&w.def().workers));
        let mut bodies = 0;
        let mut shapes = Vec::new();
        let mut joints = Vec::new();
        for _ in 0..160 {
            cases += 1;
            match r.int(0, 25) {
                0..=4 => {
                    let kind = [Dynamic, Dynamic, Static, Kinematic][r.int(0, 3) as usize];
                    let mut d =
                        BodyDef::new(kind, if r.chance(90) { r.small() } else { r.vector() });
                    d.angle = r.zero_or_float();
                    if r.chance(20) {
                        d.linear_velocity = r.vector();
                    }
                    if r.chance(20) {
                        d.angular_velocity = r.float();
                    }
                    if r.chance(10) {
                        d.gravity_scale = r.float();
                    }
                    d.bullet = r.chance(10);
                    let b = w.create_body(&d);
                    if b >= 0 {
                        bodies = bodies.max(b as usize + 1);
                        created += 1;
                        assert!(valid_vector(w.position(b)));
                    } else {
                        assert_eq!(b, -1);
                    }
                }
                5..=8 => {
                    let mut d = ShapeDef {
                        density: r.positive(),
                        friction: r.positive(),
                        restitution: r.zero_or_float(),
                        sensor: r.chance(10),
                        one_way: r.chance(10),
                        ..ShapeDef::default()
                    };
                    if r.chance(10) {
                        d.rolling_resistance = r.float();
                    }
                    let s = w.add_shape(r.id(bodies), &r.geometry(), &d);
                    if s >= 0 {
                        shapes.push(s);
                        assert!(w.is_valid(w.shape_body(s)));
                    } else {
                        assert_eq!(s, -1);
                    }
                }
                9 | 10 => {
                    let j = w.create_joint(&r.joint(bodies));
                    if j >= 0 {
                        joints.push(j);
                    } else {
                        assert_eq!(j, -1);
                    }
                }
                11 => {
                    let j = r.pick(&joints);
                    let _ = (
                        w.joint_impulse(j),
                        w.joint_reaction_force(j),
                        w.joint_type(j),
                    );
                    w.set_motor_speed(j, r.float());
                    w.set_joint_target(j, r.vector());
                    w.set_joint_anchor_a(j, r.vector());
                    if r.chance(20) {
                        w.destroy_joint(j);
                    }
                }
                12 => {
                    let b = r.id(bodies);
                    let _ = (
                        w.body_type(b),
                        w.user_data(b),
                        w.transform(b),
                        w.center(b),
                        w.angle(b),
                        w.mass(b),
                        w.inertia(b),
                        w.linear_velocity(b),
                        w.angular_velocity(b),
                        w.is_awake(b),
                        w.shape_count(b),
                        w.interpolated_transform(b, r.float()),
                    );
                }
                13 => {
                    let b = r.id(bodies);
                    w.set_linear_velocity(b, r.vector());
                    w.set_angular_velocity(b, r.float());
                    w.apply_linear_impulse(b, r.vector(), r.chance(50).then(|| r.vector()));
                    w.apply_angular_impulse(b, r.float());
                }
                14 => {
                    let b = r.id(bodies);
                    w.apply_force(b, r.vector(), r.chance(50).then(|| r.vector()));
                    w.apply_torque(b, r.float());
                    w.set_transform(b, r.point(), r.float());
                }
                15 => {
                    let b = r.id(bodies);
                    if r.chance(50) {
                        w.wake(b);
                    } else {
                        w.sleep(b);
                    }
                    if r.chance(10) {
                        w.destroy_body(b);
                    }
                }
                16 => {
                    let s = r.pick(&shapes);
                    let _ = (
                        w.shape_body(s),
                        w.shape_user_data(s),
                        w.is_sensor(s),
                        w.contact_impulse(s, r.id(shapes.len())),
                    );
                    let _ = (r.id(bodies), r.id(bodies), r.vector(), r.float());
                }
                17 => {
                    let _ = w.ray_cast_closest(r.point(), r.point(), r.next() as u32);
                    let _ = w.query_point(r.point(), u32::MAX);
                }
                18 => {
                    for b in w.region(r.vector(), r.vector(), r.int(-3, 200)) {
                        assert!(w.is_valid(b));
                    }
                }
                19 => {
                    let _ = w.shape_cast(
                        &r.geometry(),
                        Transform {
                            p: r.small(),
                            q: if r.chance(80) {
                                V2::new(1., 0.)
                            } else {
                                r.vector()
                            },
                        },
                        r.point(),
                        u32::MAX,
                    );
                }
                20 => {
                    let _ = w.cast_box(&BoxCast {
                        half_size: if r.chance(80) {
                            V2::new(r.positive(), r.positive())
                        } else {
                            r.vector()
                        },
                        radius: r.zero_or_float(),
                        from: r.small(),
                        translation: r.point(),
                        ignore: r.id(bodies),
                        category: 1,
                        mask: u32::MAX,
                        one_way: r.chance(50),
                        skips_separating: false,
                    });
                }
                21 => {
                    let mut remove = vec![];
                    w.visit_contact_impulses(|a, _, _| {
                        if r.chance(5) {
                            remove.push(a);
                        }
                    });
                    for b in remove {
                        w.destroy_body(b);
                    }
                }
                22 => {
                    if r.chance(30) {
                        w.configure(WorldDef {
                            workers: r.int(-10, 1_000_000) as isize,
                            ..*w.def()
                        });
                    }
                    if r.chance(30) {
                        w.set_gravity(r.vector());
                    }
                    if r.chance(20) {
                        w.configure(WorldDef {
                            max_bodies: r.int(-10, 1 << 22) as isize,
                            ..*w.def()
                        });
                    }
                    assert!((1..=MAX_WORKERS).contains(&w.def().workers));
                    assert!(valid_vector(w.def().gravity));
                }
                _ => {
                    w.step(
                        if r.chance(85) { 1. / 60. } else { r.float() },
                        if r.chance(90) { 4 } else { r.int(-5, 100) },
                    );
                    for event in w
                        .contact_begin_events()
                        .iter()
                        .chain(w.contact_end_events())
                        .chain(w.sensor_begin_events())
                        .chain(w.sensor_end_events())
                    {
                        let _ = w.contact_impulse(event.shape_a, event.shape_b);
                    }
                }
            }
        }
    }
    assert!(cases >= 400_000);
    assert!(created > 10_000);
}

#[test]
fn rejected_admissions_report_a_reason() {
    let mut w = World::new(WorldDef::default());
    assert_eq!(
        w.create_body(&BodyDef::new(Dynamic, V2::new(f32::NAN, 0.))),
        -1
    );
    assert!(w.last_admission_error().is_some());
    let b = w.create_body(&BodyDef::new(Dynamic, V2::ZERO));
    assert_eq!(
        w.add_shape(
            b,
            &Geometry::Polygon {
                points: (0..300).map(|i| V2::new(i as f32, 0.)).collect(),
                radius: 0.
            },
            &ShapeDef::default()
        ),
        -1
    );
    assert_eq!(
        w.add_shape(
            b,
            &Geometry::Circle {
                center: V2::new(f32::INFINITY, 0.),
                radius: 1.
            },
            &ShapeDef::default()
        ),
        -1
    );
    assert_eq!(
        w.create_joint(&JointDef::new(JointType::Distance, b, 99)),
        -1
    );
    assert_eq!(w.shape_body(i32::MAX), -1);
    assert_eq!(w.position(-1), V2::ZERO);
    w.configure(WorldDef {
        workers: 1 << 30,
        ..*w.def()
    });
    assert_eq!(w.def().workers, MAX_WORKERS);
}
