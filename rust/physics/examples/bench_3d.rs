#![forbid(unsafe_code)]

use std::env;
use std::time::Instant;

use loom_bridge::physics_kernels;
use loom_physics::Kernels;
use loom_physics::math::{Quat, V3};
use loom_physics::scenes::Scenes;
use loom_physics::shapes::Geometry;
use loom_physics::world::World;
use loom_physics::world_types::{BodyDef, BodyType, JointDef, JointType, Profile, ShapeDef};

struct BenchResult {
    name: String,
    bodies: usize,
    steps: usize,
    avg: f64,
    median: f64,
    p95: f64,
    max_step: f64,
    awake: usize,
    bytes_per_body: usize,
    contacts: usize,
    note: String,
}

struct Config {
    trace_every: usize,
    quick: bool,
    filter: Option<String>,
    workers: usize,
    steps_override: Option<usize>,
    phases: bool,
    memory: bool,
    solve_min: Option<usize>,
    portable: bool,
}

fn parse_args() -> Config {
    let args: Vec<String> = env::args().collect();
    let mut cfg = Config {
        trace_every: 0,
        quick: false,
        filter: None,
        workers: 4,
        steps_override: None,
        phases: false,
        memory: false,
        solve_min: None,
        portable: false,
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--trace" => {
                if i + 1 < args.len() {
                    cfg.trace_every = args[i + 1].parse().unwrap_or(0);
                    i += 1;
                }
            }
            "--quick" => cfg.quick = true,
            "--only" => {
                if i + 1 < args.len() {
                    cfg.filter = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--threads" => {
                if i + 1 < args.len() {
                    cfg.workers = args[i + 1].parse().unwrap_or(1);
                    i += 1;
                }
            }
            "--steps" => {
                if i + 1 < args.len() {
                    cfg.steps_override = Some(args[i + 1].parse().unwrap_or(300));
                    i += 1;
                }
            }
            "--phases" => cfg.phases = true,
            "--memory" => cfg.memory = true,
            "--portable" => cfg.portable = true,
            "--solve-min" => {
                if i + 1 < args.len() {
                    cfg.solve_min = Some(args[i + 1].parse().unwrap_or(512));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    cfg
}

fn mixed_world(n: usize, heightfield: bool) -> (World, Vec<i32>) {
    let mut w = World::default();
    if heightfield {
        let _ = Scenes::heightfield_ground(&mut w, 32, 40.0);
    } else {
        Scenes::ground(&mut w, 30.0);
    }
    Scenes::walls(&mut w, 13.0, 6.0);
    let b = Scenes::mixed(&mut w, n, 7, 12.0);
    (w, b)
}

fn pyramid_world(rows: usize) -> (World, Vec<i32>) {
    let mut w = World::default();
    Scenes::ground(&mut w, 50.0);
    let b = Scenes::pyramid(&mut w, rows, 0.5);
    (w, b)
}

fn square_pyramid_world(levels: usize) -> (World, Vec<i32>) {
    let mut w = World::default();
    Scenes::ground(&mut w, 50.0);
    let b = Scenes::square_pyramid(&mut w, levels, 0.5);
    (w, b)
}

fn tower_world(h: usize) -> (World, Vec<i32>) {
    let mut w = World::default();
    Scenes::ground(&mut w, 50.0);
    let b = Scenes::tower(&mut w, h, 0.5, 0.0);
    (w, b)
}

fn chain_world(n: usize) -> (World, Vec<i32>) {
    let mut w = World::default();
    Scenes::ground(&mut w, 50.0);
    let mut out = Vec::with_capacity(n * 20);
    let capsule = Geometry::Capsule {
        half_height: 0.15,
        radius: 0.1,
    };
    for k in 0..n {
        let x0 = (k as f32) * 2.0 - (n as f32);
        let anchor = w.create_body(BodyDef::new(
            BodyType::Static,
            V3::new(x0, 12.0, 0.0),
            Quat::IDENTITY,
        ));
        let mut prev = anchor;
        for i in 0..20 {
            let b = w.create_body(BodyDef::new(
                BodyType::Dynamic,
                V3::new(x0, 12.0, ((i + 1) as f32) * 0.5),
                Quat::IDENTITY,
            ));
            w.add_shape(b, &capsule, ShapeDef::new(1.0, 0.6, 0.0, false, false));
            let mut jd = JointDef::new(
                if i % 2 == 0 {
                    JointType::Ball
                } else {
                    JointType::Hinge
                },
                prev,
                b,
            );
            jd.world_anchor = Some(V3::new(x0, 12.0, (i as f32) * 0.5 + 0.25));
            jd.world_axis = Some(V3::new(1.0, 0.0, 0.0));
            w.create_joint(jd);
            prev = b;
            out.push(b);
        }
    }
    (w, out)
}

fn stack_check(w: &World, bodies: &[i32]) -> String {
    let mut max_drift: f32 = 0.0;
    let mut top_y: f32 = f32::NEG_INFINITY;
    for &b in bodies {
        let p = w.position(b);
        let dx = (p.x * 2.0 - (p.x * 2.0).round()).abs() / 2.0;
        let dz = (p.z * 2.0 - (p.z * 2.0).round()).abs() / 2.0;
        max_drift = max_drift.max(dx.max(dz));
        top_y = top_y.max(p.y);
    }
    format!("top y {:.3}, max xz drift {:.3}", top_y, max_drift)
}

fn run_scene(
    cfg: &Config,
    name: &str,
    make: fn() -> (World, Vec<i32>),
    steps: usize,
    hz: f32,
    check: Option<fn(&World, &[i32]) -> String>,
) -> BenchResult {
    let (mut w, bodies) = make();
    let mut def = w.def;
    def.workers = cfg.workers;
    if let Some(smin) = cfg.solve_min {
        def.parallel_solve_bundles = smin;
    }
    w.set_def(def);
    w.solver_ws.kernels = if cfg.portable {
        Kernels::default()
    } else {
        physics_kernels()
    };
    w.watchdog.enabled = false;
    w.profiling = cfg.phases;

    let mut phases = Profile::default();
    let dt = 1.0 / hz;
    let mut times = vec![0.0f64; steps];
    let warm = (steps / 4).min(10);

    for s in 0..steps {
        let t0 = Instant::now();
        w.step(dt, 4);
        times[s] = t0.elapsed().as_secs_f64() * 1e3;
        if cfg.trace_every > 0 && s % cfg.trace_every == 0 {
            println!(
                "    step {} awake {} contacts {} touching {} ms {:.3}",
                s,
                w.awake_body_count,
                w.contact_count(),
                w.touching_contact_count(),
                times[s]
            );
        }
        if w.profiling {
            phases.pairs += w.profile.pairs;
            phases.collide += w.profile.collide;
            phases.solve += w.profile.solve;
            phases.finalize += w.profile.finalize;
            phases.continuous += w.profile.continuous;
            phases.sleep += w.profile.sleep;
        }
    }

    if w.profiling {
        let n = steps as f64;
        println!(
            "  {} phases ms: pairs {:.3} collide {:.3} solve {:.3} finalize {:.3} continuous {:.3} sleep {:.3}",
            name,
            phases.pairs / n,
            phases.collide / n,
            phases.solve / n,
            phases.finalize / n,
            phases.continuous / n,
            phases.sleep / n
        );
    }

    if cfg.memory {
        let mut rep: Vec<(&'static str, usize)> = w
            .memory_report()
            .into_iter()
            .filter(|&(_, bytes)| bytes > 4096)
            .collect();
        rep.sort_by(|a, b| b.1.cmp(&a.1));
        let line: Vec<String> = rep
            .into_iter()
            .map(|(k, b)| format!("{} {}K", k, b / 1024))
            .collect();
        println!("  {}", line.join(", "));
    }

    let measured = &times[warm..];
    let mut sorted = measured.to_vec();
    sorted.sort_by(f64::total_cmp);
    let avg = measured.iter().sum::<f64>() / (measured.len().max(1) as f64);
    let median = sorted[sorted.len() / 2];
    let p95_idx = ((sorted.len() as f64) * 0.95) as usize;
    let p95 = sorted[p95_idx.min(sorted.len().saturating_sub(1))];
    let max_step = *sorted.last().unwrap_or(&0.0);

    BenchResult {
        name: name.to_string(),
        bodies: w.body_count,
        steps,
        avg,
        median,
        p95,
        max_step,
        awake: w.awake_body_count,
        bytes_per_body: w.memory_bytes() / w.body_count.max(1),
        contacts: w.touching_contact_count(),
        note: check.map_or_else(String::new, |f| f(&w, &bodies)),
    }
}

fn make_mixed_1000() -> (World, Vec<i32>) {
    mixed_world(1000, false)
}

fn make_mixed_1000_hf() -> (World, Vec<i32>) {
    mixed_world(1000, true)
}

fn make_tower_20() -> (World, Vec<i32>) {
    tower_world(20)
}

fn make_pyramid_20() -> (World, Vec<i32>) {
    pyramid_world(20)
}

fn make_square_pyramid_10() -> (World, Vec<i32>) {
    square_pyramid_world(10)
}

fn make_chains_20() -> (World, Vec<i32>) {
    chain_world(20)
}

fn main() {
    let cfg = parse_args();
    let scenes: [(&str, fn() -> (World, Vec<i32>), usize, f32, Option<fn(&World, &[i32]) -> String>); 6] = [
        (
            "mixed 1000 (60 Hz x4)",
            make_mixed_1000,
            if cfg.quick { 120 } else { 300 },
            60.0,
            None,
        ),
        (
            "mixed 1000 on heightfield (60 Hz x4)",
            make_mixed_1000_hf,
            if cfg.quick { 120 } else { 300 },
            60.0,
            None,
        ),
        (
            "tower 20 (60 Hz x4)",
            make_tower_20,
            if cfg.quick { 120 } else { 600 },
            60.0,
            Some(stack_check),
        ),
        (
            "pyramid 20 rows (60 Hz x4)",
            make_pyramid_20,
            if cfg.quick { 120 } else { 600 },
            60.0,
            Some(stack_check),
        ),
        (
            "square pyramid 10 levels (60 Hz x4)",
            make_square_pyramid_10,
            if cfg.quick { 120 } else { 300 },
            60.0,
            Some(stack_check),
        ),
        (
            "joint chains 20x20 (60 Hz x4)",
            make_chains_20,
            if cfg.quick { 120 } else { 300 },
            60.0,
            None,
        ),
    ];

    println!("| Scene | Bodies | Steps | Avg ms | Median ms | p95 ms | Max ms | Awake at end | Touching | Bytes per body | Check |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for &(name, make, n, hz, check) in &scenes {
        if let Some(ref f) = cfg.filter {
            if !name.contains(f.as_str()) {
                continue;
            }
        }
        let r = run_scene(&cfg, name, make, cfg.steps_override.unwrap_or(n), hz, check);
        println!(
            "| {} | {} | {} | {:.3} | {:.3} | {:.3} | {:.3} | {} | {} | {} | {} |",
            r.name,
            r.bodies,
            r.steps,
            r.avg,
            r.median,
            r.p95,
            r.max_step,
            r.awake,
            r.contacts,
            r.bytes_per_body,
            r.note
        );
    }
}
