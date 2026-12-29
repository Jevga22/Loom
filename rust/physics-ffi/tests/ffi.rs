use std::ptr;
use std::thread;

use loom_bridge::*;
use loom_physics_ffi::protocol::*;
use loom_physics_ffi::*;

struct Enc(Vec<u8>);

impl Enc {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn v3(&mut self, x: f32, y: f32, z: f32) {
        self.f32(x);
        self.f32(y);
        self.f32(z);
    }
    fn f4(&mut self, x: f32, y: f32, z: f32, w: f32) {
        self.f32(x);
        self.f32(y);
        self.f32(z);
        self.f32(w);
    }
    fn quat_id(&mut self) {
        self.f4(0.0, 0.0, 0.0, 1.0);
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
    fn world_def_default(&mut self) {
        self.v3(0.0, -9.81, 0.0);
        self.f32(30.0);
        self.f32(10.0);
        self.f32(60.0);
        self.f32(5.0);
        self.f32(3.0);
        self.f32(1.0);
        self.f32(400.0);
        self.f32(0.05);
        self.f32(0.5);
        self.bool(true);
        self.bool(true);
        self.u32(2);
        self.u32(512);
        self.u32(16000);
        self.u32(8000);
        self.u32(200_000);
        self.u32(64);
        self.f32(10000.0);
        self.f32(1.5);
        self.u32(256);
        self.f64(8.0);
        self.u32(60);
    }
    fn body_def(&mut self, btype: u8, pos: [f32; 3], user_data: i32) {
        self.u8(btype);
        self.v3(pos[0], pos[1], pos[2]);
        self.quat_id();
        self.v3(0.0, 0.0, 0.0);
        self.v3(0.0, 0.0, 0.0);
        self.f32(0.0);
        self.f32(0.05);
        self.f32(1.0);
        self.u8(4 | 8);
        self.i32(user_data);
    }
    fn shape_def(&mut self, is_sensor: bool, enable_events: bool, user_data: i32) {
        self.f32(1.0);
        self.f32(0.6);
        self.f32(0.0);
        self.u8(u8::from(is_sensor) | (u8::from(enable_events) << 1));
        self.u32(1);
        self.u32(u32::MAX);
        self.v3(0.0, 0.0, 0.0);
        self.quat_id();
        self.i32(user_data);
    }
    fn particle_collider(&mut self, center: [f32; 3], half: [f32; 3], is_3d: bool) {
        self.v3(center[0], center[1], center[2]);
        self.v3(half[0], half[1], half[2]);
        self.quat_id();
        self.f32(0.0);
        self.u32(1);
        self.u32(u32::MAX);
        self.u8(u8::from(is_3d) << 1);
    }
    fn deformable_spec(&mut self, kind: u8, center: [f32; 3], size: [f32; 3], count: u32, is_3d: bool, pinned: bool, tear_ratio: f32) {
        self.u8(kind);
        self.v3(center[0], center[1], center[2]);
        self.v3(size[0], size[1], size[2]);
        self.u32(count);
        self.u8(u8::from(is_3d) | (u8::from(pinned) << 1));
        self.f32(1.0);
        self.f32(0.001);
        self.f32(0.55);
        self.f32(0.6);
        self.f32(tear_ratio);
        self.f32(3.0);
        self.v3(0.0, 0.0, 0.0);
        self.u64(1);
    }
}

struct Dec<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Dec<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        s
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn f64(&mut self) -> f64 {
        f64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    fn v3(&mut self) -> [f32; 3] {
        [self.f32(), self.f32(), self.f32()]
    }
    fn f4(&mut self) -> [f32; 4] {
        [self.f32(), self.f32(), self.f32(), self.f32()]
    }
    fn str(&mut self) -> String {
        let n = self.u32() as usize;
        std::str::from_utf8(self.take(n)).unwrap().to_owned()
    }
    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
}

fn create(definition: &[u8]) -> u64 {
    world_create(definition, physics_kernels()).unwrap_or(0)
}

fn exec(handle: u64, input: &[u8], output: &mut [u8], length: &mut usize) -> i32 {
    world_exec_decoded(handle, decode_world_batch(input), |answer| {
        *length = answer.len();
        let Some(output) = output.get_mut(..answer.len()) else { return LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL };
        output.copy_from_slice(answer);
        LOOM_PHYSICS_OK
    })
}

fn world_exec_ok(handle: u64, input: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 65536];
    let mut out_len: usize = 0;
    let rc = exec(handle, &input, &mut out, &mut out_len);
    if rc == LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL {
        out.resize(out_len, 0);
        let rc2 = loom_physics_world_read_out(handle, out.as_mut_ptr(), out.len(), &mut out_len);
        assert_eq!(rc2, LOOM_PHYSICS_OK);
    } else {
        assert_eq!(rc, LOOM_PHYSICS_OK);
    }
    out.truncate(out_len);
    out
}

fn deform_exec_ok(handle: u64, input: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 65536];
    let mut out_len: usize = 0;
    let rc = loom_physics_deformable_exec(
        handle,
        input.as_ptr(),
        input.len(),
        out.as_mut_ptr(),
        out.len(),
        &mut out_len,
    );
    if rc == LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL {
        out.resize(out_len, 0);
        let rc2 =
            loom_physics_deformable_read_out(handle, out.as_mut_ptr(), out.len(), &mut out_len);
        assert_eq!(rc2, LOOM_PHYSICS_OK);
    } else {
        assert_eq!(rc, LOOM_PHYSICS_OK);
    }
    out.truncate(out_len);
    out
}

fn stateless_ok(input: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 65536];
    let mut out_len: usize = 0;
    let rc = loom_physics_stateless_exec(
        input.as_ptr(),
        input.len(),
        out.as_mut_ptr(),
        out.len(),
        &mut out_len,
    );
    if rc == LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL {
        out.resize(out_len, 0);
        let rc2 = loom_physics_stateless_exec(
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            out.len(),
            &mut out_len,
        );
        assert_eq!(rc2, LOOM_PHYSICS_OK);
    } else {
        assert_eq!(rc, LOOM_PHYSICS_OK);
    }
    out.truncate(out_len);
    out
}

#[test]
fn pointer_and_handle_validation() {
    let h = create(&[]);
    assert_ne!(h, 0);

    let mut out = [0u8; 32];
    let mut out_len: usize = 0;
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 4, out.as_mut_ptr(), out.len(), &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_stateless_exec(
            out.as_ptr(),
            64 * 1024 * 1024 + 1,
            out.as_mut_ptr(),
            out.len(),
            &mut out_len
        ),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 0, out.as_mut_ptr(), out.len(), ptr::null_mut()),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 0, ptr::null_mut(), 8, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 0, out.as_mut_ptr(), usize::MAX, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_world_read_out(h, ptr::null_mut(), 4, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_world_read_out(h, out.as_mut_ptr(), 4, ptr::null_mut()),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );

    assert_eq!(loom_physics_world_destroy(0), LOOM_PHYSICS_ERR_INVALID_HANDLE);
    assert_eq!(
        loom_physics_world_destroy(0xDEAD_BEEF_0000_0001),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(
        exec(0, &[], &mut [], &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(
        loom_physics_world_read_out(0, ptr::null_mut(), 0, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );

    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);
    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_ERR_INVALID_HANDLE);

    let h2 = create(&[]);
    assert_ne!(h2, 0);
    assert_ne!(h2, h);
    assert_eq!(
        loom_physics_world_read_out(h, ptr::null_mut(), 0, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(loom_physics_world_destroy(h2), LOOM_PHYSICS_OK);

    assert_eq!(
        loom_physics_deformable_create(ptr::null(), 1, out.as_mut_ptr(), out.len(), &mut out_len),
        0
    );
    assert_eq!(
        loom_physics_deformable_create(ptr::null(), 0, out.as_mut_ptr(), out.len(), ptr::null_mut()),
        0
    );
    assert_eq!(
        loom_physics_deformable_destroy(0),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(
        loom_physics_deformable_exec(0, ptr::null(), 0, ptr::null_mut(), 0, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(
        loom_physics_deformable_read_out(0, ptr::null_mut(), 0, &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_HANDLE
    );
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 1, out.as_mut_ptr(), out.len(), &mut out_len),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
    assert_eq!(
        loom_physics_stateless_exec(ptr::null(), 0, out.as_mut_ptr(), out.len(), ptr::null_mut()),
        LOOM_PHYSICS_ERR_INVALID_ARGS
    );
}

#[test]
fn buffer_too_small_read_out_never_double_steps() {
    let h = create(&[]);
    assert_ne!(h, 0);

    let mut setup = Enc::new();
    setup.u32(2);
    setup.u8(WORLD_OP_CREATE_BODY);
    setup.body_def(2, [0.0, 10.0, 0.0], 77);
    setup.u8(WORLD_OP_ADD_SHAPE);
    setup.i32(0);
    setup.u8(0);
    setup.f32(0.5);
    setup.shape_def(false, false, 11);
    let _ = world_exec_ok(h, &setup.0);

    let mut step_cmd = Enc::new();
    step_cmd.u32(1);
    step_cmd.u8(WORLD_OP_STEP);
    step_cmd.f32(1.0 / 60.0);
    step_cmd.u32(4);
    step_cmd.u32(SNAP_ALL);

    let mut tiny = [0u8; 4];
    let mut needed: usize = 0;
    let rc = exec(h, &step_cmd.0, &mut tiny, &mut needed);
    assert_eq!(rc, LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL);
    assert!(needed > 4);

    let mut exact = vec![0u8; needed];
    let mut got: usize = 0;
    let rc2 = loom_physics_world_read_out(h, exact.as_mut_ptr(), exact.len(), &mut got);
    assert_eq!(rc2, LOOM_PHYSICS_OK);
    assert_eq!(got, needed);

    let mut d = Dec::new(&exact);
    assert_eq!(d.u32(), 1);
    assert_eq!(d.u32(), SNAP_ALL);
    let slot_count = d.u32();
    assert_eq!(slot_count, 1);
    assert_eq!(d.u32(), 1);
    let _awake = d.u32();
    let _joints = d.u32();
    let _contacts = d.u32();
    let _touching = d.u32();
    let step_count = d.u64();
    assert_eq!(step_count, 1);

    let mut second_read = vec![0u8; needed];
    let mut got2: usize = 0;
    assert_eq!(
        loom_physics_world_read_out(h, second_read.as_mut_ptr(), second_read.len(), &mut got2),
        LOOM_PHYSICS_OK
    );
    assert_eq!(second_read, exact);
    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);

    let mut spec = Enc::new();
    spec.deformable_spec(0, [0.0, 5.0, 0.0], [1.0, 1.0, 0.0], 12, false, false, 0.0);
    let mut init_needed: usize = 0;
    let dh = loom_physics_deformable_create(
        spec.0.as_ptr(),
        spec.0.len(),
        ptr::null_mut(),
        0,
        &mut init_needed,
    );
    assert_ne!(dh, 0);
    assert!(init_needed > 0);
    let mut init_buf = vec![0u8; init_needed];
    let mut init_got: usize = 0;
    assert_eq!(
        loom_physics_deformable_read_out(dh, init_buf.as_mut_ptr(), init_buf.len(), &mut init_got),
        LOOM_PHYSICS_OK
    );
    assert_eq!(init_got, init_needed);

    let mut dstep = Enc::new();
    dstep.u32(1);
    dstep.u8(DEFORM_OP_STEP);
    dstep.u32(2);
    dstep.v3(0.0, -9.81, 0.0);
    dstep.bool(false);
    dstep.u32(0);
    dstep.u32(0);
    dstep.bool(false);
    dstep.bool(false);
    dstep.bool(false);
    dstep.u32(0);

    let mut d_needed: usize = 0;
    let drc = loom_physics_deformable_exec(
        dh,
        dstep.0.as_ptr(),
        dstep.0.len(),
        ptr::null_mut(),
        0,
        &mut d_needed,
    );
    assert_eq!(drc, LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL);
    assert!(d_needed > 0);

    let mut d_out1 = vec![0u8; d_needed];
    let mut d_got1: usize = 0;
    assert_eq!(
        loom_physics_deformable_read_out(dh, d_out1.as_mut_ptr(), d_out1.len(), &mut d_got1),
        LOOM_PHYSICS_OK
    );
    let mut d_out2 = vec![0u8; d_needed];
    let mut d_got2: usize = 0;
    assert_eq!(
        loom_physics_deformable_read_out(dh, d_out2.as_mut_ptr(), d_out2.len(), &mut d_got2),
        LOOM_PHYSICS_OK
    );
    assert_eq!(d_out1, d_out2);
    assert_eq!(loom_physics_deformable_destroy(dh), LOOM_PHYSICS_OK);
}

#[test]
fn malformed_protocol_fuzzing_is_safe() {
    let wh = create(&[]);
    assert_ne!(wh, 0);

    let mut spec = Enc::new();
    spec.deformable_spec(0, [0.0, 0.0, 0.0], [1.0, 1.0, 0.0], 8, false, false, 0.0);
    let mut buf = vec![0u8; 4096];
    let mut out_len: usize = 0;
    let dh = loom_physics_deformable_create(
        spec.0.as_ptr(),
        spec.0.len(),
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_len,
    );
    assert_ne!(dh, 0);

    let crafted: Vec<Vec<u8>> = vec![
        vec![],
        vec![0xFF],
        vec![0xFF, 0xFF, 0xFF, 0xFF],
        vec![1, 0, 0, 0, 0xFE],
        vec![1, 0, 0, 0, WORLD_OP_CREATE_BODY],
        vec![1, 0, 0, 0, WORLD_OP_ADD_SHAPE, 0, 0, 0, 0, 3, 0xFF, 0xFF, 0xFF, 0x7F],
        vec![1, 0, 0, 0, DEFORM_OP_STEP, 1, 0, 0, 0, 0, 0, 0, 0],
        vec![STATELESS_OP_HULL_BUILD, 0xFF, 0xFF, 0xFF, 0x7F],
        vec![STATELESS_OP_HEIGHT_SAMPLES_PATCH_RANGES, 4, 0, 0, 0, 4, 0, 0, 0],
    ];
    for payload in &crafted {
        let _ = create(payload);
        let rc_w = exec(wh, &payload, &mut buf, &mut out_len);
        assert!(rc_w == LOOM_PHYSICS_ERR_PROTOCOL || rc_w == LOOM_PHYSICS_OK);
        let rc_d = loom_physics_deformable_exec(
            dh,
            payload.as_ptr(),
            payload.len(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut out_len,
        );
        assert!(rc_d == LOOM_PHYSICS_ERR_PROTOCOL || rc_d == LOOM_PHYSICS_OK);
        let rc_s = loom_physics_stateless_exec(
            payload.as_ptr(),
            payload.len(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut out_len,
        );
        assert!(rc_s == LOOM_PHYSICS_ERR_PROTOCOL || rc_s == LOOM_PHYSICS_OK);
    }

    let mut state: u64 = 0x1234_5678_9ABC_DEF0;
    for case in 0..256 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let len = ((state >> 56) as usize) % 64;
        let mut bytes = Vec::with_capacity(len);
        for _ in 0..len {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            bytes.push((state >> 48) as u8);
        }
        let _ = exec(wh, &bytes, &mut buf, &mut out_len);
        let _ = loom_physics_deformable_exec(
            dh,
            bytes.as_ptr(),
            bytes.len(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut out_len,
        );
        let _ = loom_physics_stateless_exec(
            bytes.as_ptr(),
            bytes.len(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut out_len,
        );
        if case % 16 == 0 {
            let h_tmp = create(&bytes);
            if h_tmp != 0 {
                assert_eq!(loom_physics_world_destroy(h_tmp), LOOM_PHYSICS_OK);
            }
        }
    }

    let mut snap = Enc::new();
    snap.u32(1);
    snap.u8(WORLD_OP_GET_SNAPSHOT);
    snap.u32(SNAP_BODIES);
    let out = world_exec_ok(wh, &snap.0);
    assert!(!out.is_empty());

    assert_eq!(loom_physics_world_destroy(wh), LOOM_PHYSICS_OK);
    assert_eq!(loom_physics_deformable_destroy(dh), LOOM_PHYSICS_OK);
}

#[test]
fn updating_the_previous_snapshot_matches_a_full_read_after_sleep_and_wake() {
    let h = create(&[]);
    let mut setup = Enc::new();
    setup.u32(3);
    for id in 0..3 {
        setup.u8(WORLD_OP_CREATE_BODY);
        setup.body_def(if id == 1 { 2 } else { 0 }, [0.0, id as f32, 0.0], id);
    }
    world_exec_ok(h, &setup.0);

    let mut snapshot = vec![0; 1];
    for op in [None, Some(WORLD_OP_SLEEP), None, Some(WORLD_OP_WAKE), None] {
        let mut batch = Enc::new();
        batch.u32(if op.is_some() { 2 } else { 1 });
        if let Some(op) = op {
            batch.u8(op);
            batch.i32(1);
        }
        batch.u8(WORLD_OP_STEP);
        batch.f32(1.0 / 60.0);
        batch.u32(4);
        batch.u32(SNAP_ALL);
        let needed = world_update(h, &batch.0, &mut snapshot);
        let mut full = vec![0; needed];
        let mut len = 0;
        let rc = loom_physics_world_read_out(h, full.as_mut_ptr(), full.len(), &mut len);
        assert_eq!(rc, LOOM_PHYSICS_OK);
        assert_eq!(needed, len);
        if snapshot.len() == 1 {
            snapshot = full;
        } else {
            assert_eq!(snapshot, full);
        }
    }
    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);
}

#[test]
fn step_matches_a_fresh_snapshot_when_a_sleeping_body_is_pushed() {
    use loom_physics::math::V3;
    use loom_physics::shapes::Geometry;
    use loom_physics::world_types::{BodyDef, BodyType, WorldDef};
    use WorldCommand::*;

    let h = world_create(&[], Kernels::default()).unwrap();
    let run = |commands| {
        let mut bytes = Vec::new();
        let status = world_exec_decoded(h, Ok(commands), |out| {
            bytes.extend_from_slice(out);
            LOOM_PHYSICS_OK
        });
        assert_eq!(status, LOOM_PHYSICS_OK);
        bytes
    };
    run(vec![
        SetDef(WorldDef {
            enable_sleep: false,
            ..WorldDef::default()
        }),
        SceneGround(10.0),
    ]);
    for (body, body_type) in [(1, BodyType::Kinematic), (2, BodyType::Dynamic)] {
        run(vec![
            CreateBody(BodyDef {
                body_type,
                position: V3::new(0.0, 5.0 + body as f32 * 0.9, 0.0),
                ..BodyDef::default()
            }),
            AddShape {
                body,
                geometry: Geometry::Sphere { radius: 0.5 },
                def: Default::default(),
            },
        ]);
    }
    let step = || Step {
        dt: 1.0 / 60.0,
        substeps: 4,
        snapshot_flags: SNAP_ALL,
    };
    run(vec![
        SetLinearVelocity {
            body: 1,
            velocity: V3::new(0.0, 0.3, 0.0),
        },
        step(),
    ]);
    run(vec![Sleep(2), step()]);
    assert_eq!(run(vec![step()]), run(vec![GetSnapshot(SNAP_ALL)]));
    assert_eq!(world_destroy(h), LOOM_PHYSICS_OK);
}

#[test]
fn world_full_round_trip_and_queries() {
    let mut def = Enc::new();
    def.world_def_default();
    let h = create(&def.0);
    assert_ne!(h, 0);

    let mut batch = Enc::new();
    batch.u32(11);

    batch.u8(WORLD_OP_SET_PROFILING);
    batch.bool(true);

    batch.u8(WORLD_OP_SCENE_GROUND);
    batch.f32(25.0);

    batch.u8(WORLD_OP_CREATE_BODY);
    batch.body_def(2, [0.0, 1.5, 0.0], 101);

    batch.u8(WORLD_OP_ADD_SHAPE);
    batch.i32(1);
    batch.u8(1);
    batch.v3(0.5, 0.5, 0.5);
    batch.shape_def(false, true, 201);

    batch.u8(WORLD_OP_CREATE_BODY);
    batch.body_def(0, [0.0, 0.5, 0.0], 102);

    batch.u8(WORLD_OP_ADD_SHAPE);
    batch.i32(2);
    batch.u8(0);
    batch.f32(1.0);
    batch.shape_def(true, true, 202);

    batch.u8(WORLD_OP_CREATE_BODY);
    batch.body_def(2, [4.0, 2.0, 0.0], 103);

    batch.u8(WORLD_OP_ADD_SHAPE);
    batch.i32(3);
    batch.u8(2);
    batch.f32(0.5);
    batch.f32(0.3);
    batch.shape_def(false, false, 203);

    batch.u8(WORLD_OP_CREATE_JOINT);
    batch.u8(1);
    batch.i32(0);
    batch.i32(3);
    batch.u8(1 | 4 | 32);
    batch.v3(4.0, 3.0, 0.0);
    batch.v3(0.0, 0.0, 1.0);
    batch.v3(0.0, 0.0, 0.0);
    batch.v3(0.0, 0.0, 0.0);
    batch.v3(0.0, 1.0, 0.0);
    batch.f32(0.0);
    batch.f32(0.0);
    batch.f32(2.0);
    batch.f32(50.0);
    batch.f32(0.0);
    batch.f32(0.0);
    batch.f32(-1.0);

    batch.u8(WORLD_OP_APPLY_LINEAR_IMPULSE);
    batch.i32(1);
    batch.v3(0.0, -5.0, 0.0);
    batch.bool(false);

    batch.u8(WORLD_OP_STEP);
    batch.f32(1.0 / 60.0);
    batch.u32(4);
    batch.u32(SNAP_ALL | SNAP_MEMORY);

    let out = world_exec_ok(h, &batch.0);
    let mut d = Dec::new(&out);
    assert_eq!(d.u32(), 11);
    assert_eq!(d.i32(), 0);
    assert_eq!(d.i32(), 1);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 1);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 2);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 2);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 3);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 3);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 0);
    assert_eq!(d.str(), "");

    let snap_flags = d.u32();
    assert_eq!(snap_flags, SNAP_ALL | SNAP_MEMORY);
    let slot_count = d.u32();
    assert_eq!(slot_count, 4);
    let body_count = d.u32();
    assert_eq!(body_count, 4);
    let _awake = d.u32();
    assert_eq!(d.u32(), 1);
    let _contacts = d.u32();
    let _touching = d.u32();
    assert_eq!(d.u64(), 1);
    let wflags = d.u8();
    assert_ne!(wflags & 8, 0);
    let mem = d.u64();
    assert!(mem > 0);
    for _ in 0..7 {
        let _ = d.f64();
    }
    assert_eq!(d.str(), "");

    let mut body1_y = 0.0f32;
    let mut body1_user_data = 0u64;
    for i in 0..slot_count {
        let bf = d.u8();
        assert_ne!(bf & 1, 0);
        let p = d.v3();
        let _prev_p = d.v3();
        let _q = d.f4();
        let _prev_q = d.f4();
        let _v = d.v3();
        let _w = d.v3();
        let _c = d.v3();
        let _c0 = d.v3();
        let _lc = d.v3();
        let mass = d.f32();
        let _inv_mass = d.f32();
        let _inertia = [d.f32(), d.f32(), d.f32(), d.f32(), d.f32(), d.f32()];
        let ud = d.u64();
        if i == 1 {
            body1_y = p[1];
            body1_user_data = ud;
            assert!(mass > 0.0);
        }
    }
    assert!(body1_y < 1.5);
    assert_eq!(body1_user_data, 101);

    let shape_slots = d.u32();
    assert_eq!(shape_slots, 4);
    for i in 0..shape_slots {
        let sf = d.u8();
        let _b = d.i32();
        let ud = d.i32();
        if i == 2 {
            assert_ne!(sf & 2, 0);
            assert_eq!(ud, 202);
        }
    }

    let joint_slots = d.u32();
    assert_eq!(joint_slots, 1);
    let jf = d.u8();
    assert_ne!(jf & 1, 0);
    let _jimp = d.f32();
    let _jmeas = d.f32();

    let begin_n = d.u32();
    for _ in 0..begin_n {
        let _ = (d.i32(), d.i32(), d.i32(), d.i32(), d.v3(), d.v3(), d.f32(), d.f32());
    }
    let end_n = d.u32();
    for _ in 0..end_n {
        let _ = (d.i32(), d.i32(), d.i32(), d.i32(), d.v3(), d.v3(), d.f32());
    }
    let sb_n = d.u32();
    for _ in 0..sb_n {
        let _ = (d.i32(), d.i32(), d.i32(), d.i32(), d.v3(), d.v3(), d.f32(), d.u8());
    }
    let se_n = d.u32();
    for _ in 0..se_n {
        let _ = (d.i32(), d.i32(), d.i32(), d.i32(), d.v3(), d.v3(), d.f32(), d.u8());
    }
    let touch_n = d.u32();
    for _ in 0..touch_n {
        let _ = (d.i32(), d.i32(), d.v3(), d.v3(), d.f32(), d.u8());
    }
    assert_eq!(d.remaining(), 0);

    for _ in 0..30 {
        let mut s = Enc::new();
        s.u32(1);
        s.u8(WORLD_OP_STEP);
        s.f32(1.0 / 60.0);
        s.u32(4);
        s.u32(SNAP_EVENTS | SNAP_TOUCHING);
        let _ = world_exec_ok(h, &s.0);
    }

    let mut q = Enc::new();
    q.u32(6);
    q.u8(WORLD_OP_RAY_CAST_CLOSEST);
    q.v3(0.0, 5.0, 0.0);
    q.v3(0.0, -5.0, 0.0);
    q.u32(u32::MAX);

    q.u8(WORLD_OP_OVERLAP);
    q.u8(0);
    q.f32(2.0);
    q.v3(0.0, 0.5, 0.0);
    q.quat_id();
    q.u32(u32::MAX);

    q.u8(WORLD_OP_SHAPE_CAST);
    q.u8(0);
    q.f32(0.25);
    q.v3(0.0, 5.0, 0.0);
    q.quat_id();
    q.v3(0.0, -10.0, 0.0);
    q.u32(u32::MAX);
    q.u8(1);
    q.i32(-1);

    q.u8(WORLD_OP_PARTICLE_COLLIDERS);
    q.u32(16);
    q.bool(true);

    q.u8(WORLD_OP_HINGE_ANGLE);
    q.i32(0);

    q.u8(WORLD_OP_MEMORY_REPORT);

    let qout = world_exec_ok(h, &q.0);
    let mut qd = Dec::new(&qout);
    assert_eq!(qd.u32(), 6);
    assert_eq!(qd.u8(), 1);
    let _hit_shape = qd.i32();
    let _hit_body = qd.i32();
    let _hit_pt = qd.v3();
    let _hit_n = qd.v3();
    let hit_f = qd.f32();
    assert!(hit_f > 0.0 && hit_f < 1.0);

    let ov_n = qd.u32();
    assert!(ov_n >= 1);
    for _ in 0..ov_n {
        let _ = qd.i32();
    }

    assert_eq!(qd.u8(), 1);
    let _ = (qd.i32(), qd.i32(), qd.v3(), qd.v3(), qd.f32());

    let pc_n = qd.u32();
    assert_eq!(pc_n, 4);
    for _ in 0..pc_n {
        let _ = (qd.v3(), qd.f4(), qd.v3(), qd.f32(), qd.u32(), qd.u32(), qd.u8(), qd.i32());
    }

    let hinge_angle = qd.f32();
    assert!(hinge_angle.abs() > 0.01);

    let rep_n = qd.u32();
    assert!(rep_n > 10);
    for _ in 0..rep_n {
        let _name = qd.str();
        let _bytes = qd.u64();
    }
    assert_eq!(qd.remaining(), 0);

    let mut hf = Enc::new();
    hf.u32(3);
    hf.u8(WORLD_OP_CREATE_BODY);
    hf.body_def(0, [20.0, 0.0, 20.0], 500);
    hf.u8(WORLD_OP_ADD_HEIGHTFIELD_PREPARED);
    hf.i32(4);
    hf.u32(4);
    hf.u32(4);
    hf.f32(0.0);
    hf.u32(16);
    for _ in 0..16 {
        hf.f32(0.0);
    }
    hf.v3(1.0, 1.0, 1.0);
    hf.shape_def(false, false, 501);
    hf.u32(0);
    hf.u8(WORLD_OP_REFIT_HEIGHTFIELD);
    hf.u32(1);
    hf.i32(4);
    hf.u8(1);
    hf.u32(1);
    hf.u32(5);
    hf.f32(2.5);
    let hf_out = world_exec_ok(h, &hf.0);
    let mut hfd = Dec::new(&hf_out);
    assert_eq!(hfd.u32(), 3);
    assert_eq!(hfd.i32(), 4);
    assert_eq!(hfd.str(), "");
    assert_eq!(hfd.u32(), 1);
    assert_eq!(hfd.i32(), 4);
    assert_eq!(hfd.str(), "");
    assert_eq!(hfd.remaining(), 0);

    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);
}

#[test]
fn deformable_batch_step_sensors_and_surface_round_trip() {
    let mut buf = vec![0u8; 65536];
    let mut out_len: usize = 0;

    let mut spec_a = Enc::new();
    spec_a.deformable_spec(0, [0.0, 2.0, 0.0], [1.0, 1.0, 0.0], 16, false, false, 0.0);
    let ha = loom_physics_deformable_create(
        spec_a.0.as_ptr(),
        spec_a.0.len(),
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_len,
    );
    assert_ne!(ha, 0);

    let mut spec_b = Enc::new();
    spec_b.deformable_spec(0, [0.0, 0.0, 0.0], [1.5, 1.0, 0.0], 16, false, false, 0.0);
    let hb = loom_physics_deformable_create(
        spec_b.0.as_ptr(),
        spec_b.0.len(),
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_len,
    );
    assert_ne!(hb, 0);

    let mut step = Enc::new();
    step.u32(3);
    step.u8(DEFORM_OP_SET_PARAMS);
    step.f32(1.0);
    step.u32(1);
    step.u32(u32::MAX);

    step.u8(DEFORM_OP_STEP);
    step.u32(8);
    step.v3(0.0, -9.81, 0.0);
    step.bool(false);
    step.u32(1);
    step.particle_collider([0.0, -2.0, 0.0], [5.0, 0.5, 1.0], false);
    step.u32(1);
    step.u8(0);
    step.u64(hb);
    step.bool(true);
    step.bool(true);
    step.f32(-10.0);
    step.f32(-10.0);
    step.f32(10.0);
    step.f32(10.0);
    step.bool(true);
    step.u32(1);
    step.i32(42);
    step.str("zone_a");
    step.particle_collider([0.0, 2.0, 0.0], [2.0, 2.0, 1.0], false);

    step.u8(DEFORM_OP_RAYCAST);
    step.v3(-5.0, 2.0, 0.0);
    step.v3(5.0, 2.0, 0.0);

    let out = deform_exec_ok(ha, &step.0);
    let mut d = Dec::new(&out);
    assert_eq!(d.u32(), 3);
    let _flags = d.u8();
    let _torn = d.u32();
    let measure = d.f32();
    assert!(measure > 0.0);
    let center = d.v3();
    let _lo = d.v3();
    let _hi = d.v3();
    assert!(center[1] < 2.0);
    let p_n = d.u32();
    assert_eq!(p_n, 16);
    for _ in 0..p_n {
        let _ = d.v3();
    }
    let prev_n = d.u32();
    assert_eq!(prev_n, 16);
    for _ in 0..prev_n {
        let _ = d.v3();
    }
    let edge_n = d.u32();
    let bit_bytes = d.u32();
    assert_eq!(edge_n, 16);
    assert_eq!(bit_bytes, 2);
    for _ in 0..bit_bytes {
        assert_eq!(d.u8(), 0xFF);
    }
    let at_n = d.u32();
    assert_eq!(at_n, 0);
    let ev_n = d.u32();
    assert_eq!(ev_n, 1);
    assert_eq!(d.i32(), 42);
    assert_eq!(d.str(), "zone_a");
    assert_eq!(d.u8(), 1);
    let hit = d.u8();
    assert_eq!(hit, 1);
    let _frac = d.f32();
    let _norm = d.v3();
    assert_eq!(d.remaining(), 0);

    let mut exit_step = Enc::new();
    exit_step.u32(2);
    exit_step.u8(DEFORM_OP_MOVE_BY);
    exit_step.v3(50.0, 0.0, 0.0);
    exit_step.u8(DEFORM_OP_STEP);
    exit_step.u32(1);
    exit_step.v3(0.0, 0.0, 0.0);
    exit_step.bool(false);
    exit_step.u32(0);
    exit_step.u32(0);
    exit_step.bool(false);
    exit_step.bool(false);
    exit_step.bool(true);
    exit_step.u32(1);
    exit_step.i32(42);
    exit_step.str("zone_a");
    exit_step.particle_collider([0.0, 2.0, 0.0], [2.0, 2.0, 1.0], false);
    let exit_out = deform_exec_ok(ha, &exit_step.0);
    let mut ed = Dec::new(&exit_out);
    assert_eq!(ed.u32(), 2);
    let _ = (ed.u8(), ed.u32(), ed.f32(), ed.v3(), ed.v3(), ed.v3());
    let pn = ed.u32();
    for _ in 0..pn {
        let _ = ed.v3();
    }
    let prn = ed.u32();
    for _ in 0..prn {
        let _ = ed.v3();
    }
    let _en = ed.u32();
    let bb = ed.u32();
    for _ in 0..bb {
        let _ = ed.u8();
    }
    let atn = ed.u32();
    for _ in 0..atn {
        let _ = (ed.u32(), ed.u32(), ed.u32());
    }
    assert_eq!(ed.u32(), 1);
    assert_eq!(ed.i32(), 42);
    assert_eq!(ed.str(), "zone_a");
    assert_eq!(ed.u8(), 0);

    assert_eq!(loom_physics_deformable_destroy(ha), LOOM_PHYSICS_OK);
    assert_eq!(loom_physics_deformable_destroy(hb), LOOM_PHYSICS_OK);
}

#[test]
fn stateless_ops_work() {
    let mut e1 = Enc::new();
    e1.u8(STATELESS_OP_COLLIDER_PROJECT);
    e1.particle_collider([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], true);
    e1.v3(0.0, 0.5, 0.0);
    e1.v3(0.0, 2.0, 0.0);
    e1.f32(0.1);
    let r1 = stateless_ok(&e1.0);
    let mut d1 = Dec::new(&r1);
    let p = d1.v3();
    assert!(p[1] >= 1.09);

    let mut e2 = Enc::new();
    e2.u8(STATELESS_OP_HEIGHT_SAMPLES_PATCH_RANGES);
    e2.u32(4);
    e2.u32(4);
    e2.f32(0.0);
    e2.u32(16);
    for i in 0..16 {
        e2.f32(i as f32);
    }
    let r2 = stateless_ok(&e2.0);
    let mut d2 = Dec::new(&r2);
    assert_eq!(d2.u32(), 1);
    assert_eq!(d2.f32(), 0.0);
    assert_eq!(d2.f32(), 15.0);

    let mut e3 = Enc::new();
    e3.u8(STATELESS_OP_DISTANCE_QUERY);
    e3.u8(0);
    e3.f32(1.0);
    e3.v3(0.0, 0.0, 0.0);
    e3.quat_id();
    e3.u8(0);
    e3.f32(1.0);
    e3.v3(5.0, 0.0, 0.0);
    e3.quat_id();
    let r3 = stateless_ok(&e3.0);
    let mut d3 = Dec::new(&r3);
    assert_eq!(d3.u8(), 0);
    assert!((d3.f32() - 3.0).abs() < 1e-4);

    let mut e4 = Enc::new();
    e4.u8(STATELESS_OP_SOFT_STEP_GAS_COMPLIANCE);
    e4.f32(1.0);
    e4.f32(1.0);
    e4.f32(0.5);
    e4.f32(0.01);
    let r4 = stateless_ok(&e4.0);
    let mut d4 = Dec::new(&r4);
    assert!((d4.f32() - 0.01).abs() < 1e-6);
}

#[test]
fn concurrent_worlds_do_not_interfere() {
    let handles: Vec<u64> = (0..4)
        .map(|_| {
            let h = create(&[]);
            assert_ne!(h, 0);
            let mut setup = Enc::new();
            setup.u32(2);
            setup.u8(WORLD_OP_SCENE_GROUND);
            setup.f32(20.0);
            setup.u8(WORLD_OP_SCENE_TOWER);
            setup.u32(5);
            setup.f32(0.5);
            setup.f32(0.0);
            let _ = world_exec_ok(h, &setup.0);
            h
        })
        .collect();

    let threads: Vec<_> = handles
        .iter()
        .copied()
        .map(|h| {
            thread::spawn(move || {
                let mut step = Enc::new();
                step.u32(1);
                step.u8(WORLD_OP_STEP);
                step.f32(1.0 / 60.0);
                step.u32(4);
                step.u32(SNAP_BODIES);
                for _ in 0..10 {
                    let _ = world_exec_ok(h, &step.0);
                }
            })
        })
        .collect();

    for t in threads {
        t.join().unwrap();
    }
    for h in handles {
        assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);
    }
}

#[test]
fn world_inspection_and_test_helper_opcodes() {
    let h = create(&[]);
    assert_ne!(h, 0);

    let mut setup = Enc::new();
    setup.u32(7);

    setup.u8(WORLD_OP_CREATE_BODY);
    setup.body_def(0, [0.0, 0.0, 0.0], 1);

    setup.u8(WORLD_OP_ADD_SHAPE);
    setup.i32(0);
    setup.u8(1);
    setup.v3(5.0, 0.5, 5.0);
    setup.shape_def(false, false, 10);

    setup.u8(WORLD_OP_CREATE_BODY);
    setup.body_def(2, [0.0, 1.0, 0.0], 2);

    setup.u8(WORLD_OP_ADD_SHAPE);
    setup.i32(1);
    setup.u8(1);
    setup.v3(0.5, 0.5, 0.5);
    setup.shape_def(false, false, 20);

    setup.u8(WORLD_OP_ADD_TRIANGLE);
    setup.i32(0);
    setup.v3(-1.0, 0.5, -1.0);
    setup.v3(-1.0, 0.5, 1.0);
    setup.v3(1.0, 0.5, -1.0);
    setup.shape_def(false, false, 30);

    setup.u8(WORLD_OP_STEP);
    setup.f32(1.0 / 60.0);
    setup.u32(4);
    setup.u32(SNAP_BODIES);

    setup.u8(WORLD_OP_SHAPE_MASS);
    setup.i32(1);

    let out = world_exec_ok(h, &setup.0);
    let mut d = Dec::new(&out);
    assert_eq!(d.u32(), 7);
    assert_eq!(d.i32(), 0);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 0);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 1);
    assert_eq!(d.str(), "");
    assert_eq!(d.i32(), 1);
    assert_eq!(d.str(), "");
    let tri_shape = d.i32();
    assert_eq!(tri_shape, 2);

    let _snap_flags = d.u32();
    let slots = d.u32();
    assert_eq!(slots, 2);
    let _ = (d.u32(), d.u32(), d.u32(), d.u32(), d.u32(), d.u64(), d.u8(), d.u64());
    for _ in 0..7 {
        let _ = d.f64();
    }
    let _ = d.str();
    for _ in 0..slots {
        let _ = (d.u8(), d.v3(), d.v3(), d.f4(), d.f4(), d.v3(), d.v3(), d.v3(), d.v3(), d.v3(), d.f32(), d.f32());
        for _ in 0..6 {
            let _ = d.f32();
        }
        let _ = d.u64();
    }
    let mass = d.f32();
    let center = d.v3();
    let inertia = [d.v3(), d.v3(), d.v3()];
    assert!((mass - 1.0).abs() < 1e-4);
    assert!(center[0].abs() < 1e-5 && center[1].abs() < 1e-5 && center[2].abs() < 1e-5);
    assert!((inertia[0][0] - (1.0 / 6.0)).abs() < 1e-4);
    assert_eq!(d.remaining(), 0);

    let mut mut_and_inspect = Enc::new();
    mut_and_inspect.u32(6);

    mut_and_inspect.u8(WORLD_OP_MUTATE_TEST_STATE);
    mut_and_inspect.u8(1);
    mut_and_inspect.i32(1);
    mut_and_inspect.i32(-7);

    mut_and_inspect.u8(WORLD_OP_MUTATE_TEST_STATE);
    mut_and_inspect.u8(2);
    mut_and_inspect.i32(1);
    mut_and_inspect.f32(0.25);

    mut_and_inspect.u8(WORLD_OP_MUTATE_TEST_STATE);
    mut_and_inspect.u8(3);
    mut_and_inspect.i32(1);
    mut_and_inspect.f4(1.0, 2.0, 3.0, f32::from_bits(0x3F80_0000 | 3));
    mut_and_inspect.f4(0.1, 0.2, 0.3, 0.0);

    mut_and_inspect.u8(WORLD_OP_LISTED_CONTACTS);
    mut_and_inspect.i32(1);

    mut_and_inspect.u8(WORLD_OP_CONTACT_ENDS_CONTACTS);
    mut_and_inspect.i32(1);
    mut_and_inspect.u32(u32::MAX);

    mut_and_inspect.u8(WORLD_OP_INSPECT_WORLD);

    let iout = world_exec_ok(h, &mut_and_inspect.0);
    let mut id = Dec::new(&iout);
    assert_eq!(id.u32(), 6);
    assert_eq!(id.u8(), 0);
    let ce_present = id.u8();
    assert_eq!(ce_present, 0);

    let sim_n = id.u32();
    assert_eq!(sim_n, 2);
    let mut sim1_sleep = 0.0f32;
    for i in 0..sim_n {
        let _c = id.v3();
        let _q = id.f4();
        let _c0 = id.v3();
        let _lc = id.v3();
        let _inv_i = [id.v3(), id.v3(), id.v3()];
        let _m = id.f32();
        let _im = id.f32();
        let st = id.f32();
        let _min_e = id.f32();
        let _max_e = id.f32();
        let _bt = id.u8();
        let _fs = id.i32();
        if i == 1 {
            sim1_sleep = st;
        }
    }
    assert!((sim1_sleep - 0.25).abs() < 1e-6);

    let st_n = id.u32();
    assert_eq!(st_n, 2);
    let mut st1_v4 = [0.0f32; 4];
    for i in 0..st_n {
        let v4 = id.f4();
        let _w4 = id.f4();
        if i == 1 {
            st1_v4 = v4;
        }
    }
    assert_eq!(st1_v4[0], 1.0);
    assert_eq!(st1_v4[1], 2.0);
    assert_eq!(st1_v4[2], 3.0);

    let sh_n = id.u32();
    assert_eq!(sh_n, 3);
    let mut tri_poly_idx = -1i32;
    let mut box_poly_idx = -1i32;
    for i in 0..sh_n {
        let _next = id.i32();
        let kind = id.u8();
        let _flags = id.u8();
        let poly = id.i32();
        let _density = id.f32();
        let _fat = (id.v3(), id.v3());
        let _wxf = (id.v3(), id.f4());
        let _tight = (id.v3(), id.v3());
        if i == 1 {
            assert_eq!(kind, 2);
            box_poly_idx = poly;
        }
        if i == 2 {
            assert_eq!(kind, 3);
            tri_poly_idx = poly;
        }
    }
    assert!(box_poly_idx >= 0);
    assert!(tri_poly_idx >= 0);

    let poly_n = id.u32();
    assert_eq!(poly_n, 3);
    let mut tri_plane_start = 0usize;
    for i in 0..poly_n {
        let _vs = id.i32();
        let _vc = id.i32();
        let ps = id.i32();
        let _fc = id.i32();
        let _fs = id.i32();
        let _es = id.i32();
        let _ec = id.i32();
        let _flat = id.u8();
        let _is_box = id.u8();
        let _cr = id.f4();
        if i as i32 == tri_poly_idx {
            tri_plane_start = ps as usize;
        }
    }
    let pv_n = id.u32();
    assert!(pv_n >= 19);
    for _ in 0..pv_n {
        let _ = id.v3();
    }
    let pp_n = id.u32();
    let mut planes = Vec::new();
    for _ in 0..pp_n {
        planes.push(id.f4());
    }
    let tri_front = planes[tri_plane_start];

    let c_n = id.u32();
    for _ in 0..c_n {
        let _ = (id.i32(), id.i32(), id.i32(), id.i32(), id.u8());
        let mc = id.i32();
        for _ in 0..mc {
            let _ = (id.v3(), id.f32(), id.f32(), id.u32());
        }
    }
    let j_n = id.u32();
    for _ in 0..j_n {
        let _ = (id.u8(), id.i32(), id.i32(), id.u8());
    }
    let jb_n = id.u32();
    for _ in 0..jb_n {
        let _ = (id.i32(), id.i32(), id.i32(), id.i32(), id.i32());
    }
    for _ in 0..4 {
        let n = id.u32();
        for _ in 0..n {
            let _ = id.i32();
        }
    }
    let _lists_contacts = id.u8();
    let ip_n = id.u32();
    assert_eq!(ip_n, 2);
    let _ip0 = id.i32();
    assert_eq!(id.i32(), -7);
    let hf_n = id.u32();
    for _ in 0..hf_n {
        if id.u8() != 0 {
            let _ = (id.v3(), id.v3());
        }
    }
    assert_eq!(id.remaining(), 0);

    let mut box_req = Enc::new();
    box_req.u8(STATELESS_OP_HULL_BOX);
    box_req.v3(0.4, 0.3, 0.5);
    let box_bytes = stateless_ok(&box_req.0);

    let mut coll = Enc::new();
    coll.u32(5);

    coll.u8(WORLD_OP_ADD_POLY);
    coll.0.extend_from_slice(&box_bytes);
    coll.bool(true);

    coll.u8(WORLD_OP_COLLIDE_POLYS);
    coll.i32(box_poly_idx);
    coll.i32(tri_poly_idx);
    coll.v3(0.0, -0.9, 0.0);
    coll.quat_id();
    coll.u32(0);
    coll.v3(0.0, 0.0, 0.0);
    coll.quat_id();
    coll.bool(false);

    coll.u8(WORLD_OP_TRANSFORM_TRIANGLE_AND_COLLIDE);
    coll.v3(-1.0, 0.5, -1.0);
    coll.v3(-1.0, 0.5, 1.0);
    coll.v3(1.0, 0.5, -1.0);
    coll.f4(tri_front[0], tri_front[1], tri_front[2], tri_front[3]);
    coll.v3(0.0, -0.9, 0.0);
    coll.quat_id();
    coll.i32(box_poly_idx);
    coll.v3(0.0, -0.9, 0.0);
    coll.quat_id();
    coll.u32(0);
    coll.v3(0.0, 0.0, 0.0);
    coll.quat_id();
    coll.bool(true);

    coll.u8(WORLD_OP_SEGMENT_POLY);
    coll.v3(0.0, 0.6, 0.0);
    coll.v3(0.0, 0.8, 0.0);
    coll.f32(0.15);
    coll.i32(box_poly_idx);
    coll.v3(0.0, 0.0, 0.0);
    coll.quat_id();
    coll.bool(false);

    coll.u8(WORLD_OP_TRIANGLE_EDGES);
    coll.v3(-0.6, 0.4, -0.2);
    coll.v3(0.6, 0.5, 0.3);
    coll.v3(0.1, 0.9, -0.5);
    coll.v3(0.033333335, 0.6, -0.13333334);
    coll.i32(box_poly_idx);
    coll.f32(-1.0);

    let cout = world_exec_ok(h, &coll.0);
    let mut cd = Dec::new(&cout);
    assert_eq!(cd.u32(), 5);
    let added_poly = cd.i32();
    assert_eq!(added_poly, 3);

    let ref_feat = cd.u32();
    let _ref_pose = (cd.v3(), cd.f4());
    let ref_n = cd.v3();
    let ref_cnt = cd.u32();
    assert!(ref_cnt > 0);
    assert_ne!(ref_feat, 0);
    let mut ref_pts = Vec::new();
    for _ in 0..ref_cnt {
        ref_pts.push((cd.v3(), cd.f32(), cd.u32()));
    }

    let _tri_feat = cd.u32();
    let _tri_pose = (cd.v3(), cd.f4());
    let tri_n = cd.v3();
    let tri_cnt = cd.u32();
    assert_eq!(tri_cnt, ref_cnt);
    assert_eq!(tri_n, ref_n);
    for i in 0..(tri_cnt as usize) {
        let pt = (cd.v3(), cd.f32(), cd.u32());
        assert_eq!(pt, ref_pts[i]);
    }

    let seg_n = cd.v3();
    let seg_cnt = cd.u32();
    assert!(seg_cnt > 0);
    assert!(seg_n[1].abs() > 0.9);
    for _ in 0..seg_cnt {
        let _ = (cd.v3(), cd.f32(), cd.u32());
    }

    let te_sep = cd.f32();
    let _te_axis = cd.v3();
    let _te_i = cd.i32();
    let _te_j = cd.i32();
    assert!(te_sep.is_finite());
    assert_eq!(cd.remaining(), 0);

    assert_eq!(loom_physics_world_destroy(h), LOOM_PHYSICS_OK);

    let h2 = create(&[]);
    assert_ne!(h2, 0);
    let mut big = Enc::new();
    big.u32(1 + 512 * 2 + 1);
    big.u8(WORLD_OP_SCENE_GROUND);
    big.f32(60.0);
    for idx in 0..512 {
        let x = ((idx % 30) as f32) * 2.0 - 29.0;
        let z = ((idx / 30) as f32) * 2.0 - 29.0;
        big.u8(WORLD_OP_CREATE_BODY);
        big.body_def(2, [x, 0.29, z], idx);
        big.u8(WORLD_OP_ADD_SHAPE);
        big.i32(idx + 1);
        big.u8(0);
        big.f32(0.3);
        big.shape_def(false, false, idx);
    }
    big.u8(WORLD_OP_STEP);
    big.f32(1.0 / 60.0);
    big.u32(1);
    big.u32(0);
    let _ = world_exec_ok(h2, &big.0);

    let mut q = Enc::new();
    q.u32(2);
    q.u8(WORLD_OP_LISTED_CONTACTS);
    q.i32(1);
    q.u8(WORLD_OP_CONTACT_ENDS_CONTACTS);
    q.i32(1);
    q.u32(u32::MAX);
    let qout = world_exec_ok(h2, &q.0);
    let mut qd = Dec::new(&qout);
    assert_eq!(qd.u32(), 2);
    assert_eq!(qd.u8(), 1);
    assert_eq!(qd.u32(), 1);
    let lc0 = qd.i32();
    assert_eq!(qd.u8(), 1);
    assert_eq!(qd.u32(), 1);
    assert_eq!(qd.i32(), lc0);
    assert_eq!(qd.remaining(), 0);
    assert_eq!(loom_physics_world_destroy(h2), LOOM_PHYSICS_OK);
}

#[test]
fn new_stateless_opcodes_work() {
    let mut box_enc = Enc::new();
    box_enc.u8(STATELESS_OP_HULL_BOX);
    box_enc.v3(0.5, 1.0, 1.5);
    let box_out = stateless_ok(&box_enc.0);
    let mut bd = Dec::new(&box_out);
    let vc = bd.u32();
    assert_eq!(vc, 8);
    let mut verts = Vec::new();
    for _ in 0..vc {
        verts.push(bd.v3());
    }
    let fc = bd.u32();
    assert_eq!(fc, 6);
    let mut faces = Vec::new();
    for _ in 0..fc {
        faces.push((bd.i32(), bd.i32()));
    }
    let fvc = bd.u32();
    assert_eq!(fvc, 24);
    let mut face_verts = Vec::new();
    for _ in 0..fvc {
        face_verts.push(bd.i32());
    }
    let pc = bd.u32();
    assert_eq!(pc, 6);
    for _ in 0..pc {
        let _ = bd.f4();
    }
    let ec = bd.u32();
    assert_eq!(ec, 12);
    for _ in 0..ec {
        let _ = (bd.i32(), bd.i32(), bd.i32(), bd.i32());
    }
    assert_eq!(bd.remaining(), 0);

    let mut hm = Enc::new();
    hm.u8(STATELESS_OP_HULL_MASS);
    hm.u32(vc);
    for v in &verts {
        hm.v3(v[0], v[1], v[2]);
    }
    hm.u32(fc);
    for &(first, count) in &faces {
        hm.i32(first);
        hm.i32(count);
    }
    hm.u32(fvc);
    for &fv in &face_verts {
        hm.i32(fv);
    }
    hm.f32(2.0);
    let hm_out = stateless_ok(&hm.0);
    let mut hmd = Dec::new(&hm_out);
    let hm_mass = hmd.f32();
    let hm_center = hmd.v3();
    let hm_inertia = [hmd.v3(), hmd.v3(), hmd.v3()];
    assert!((hm_mass - 12.0).abs() < 1e-3);
    assert!(hm_center[0].abs() < 1e-5);
    assert_eq!(hmd.remaining(), 0);

    let mut mb = Enc::new();
    mb.u8(STATELESS_OP_MASS_OP);
    mb.u8(1);
    mb.v3(0.5, 1.0, 1.5);
    mb.f32(2.0);
    let mb_out = stateless_ok(&mb.0);
    let mut mbd = Dec::new(&mb_out);
    assert!((mbd.f32() - hm_mass).abs() < 1e-3);
    let _ = mbd.v3();
    let mb_inertia = [mbd.v3(), mbd.v3(), mbd.v3()];
    assert!((mb_inertia[0][0] - hm_inertia[0][0]).abs() < 1e-3);
    assert!((mb_inertia[1][1] - hm_inertia[1][1]).abs() < 1e-3);
    assert!((mb_inertia[2][2] - hm_inertia[2][2]).abs() < 1e-3);
    assert_eq!(mbd.remaining(), 0);

    let mut ms = Enc::new();
    ms.u8(STATELESS_OP_MASS_OP);
    ms.u8(2);
    for col in &mb_inertia {
        ms.v3(col[0], col[1], col[2]);
    }
    ms.f32(2.0);
    ms.v3(0.0, 3.0, 0.0);
    let ms_out = stateless_ok(&ms.0);
    let mut msd = Dec::new(&ms_out);
    let shifted = [msd.v3(), msd.v3(), msd.v3()];
    assert!((shifted[0][0] - (mb_inertia[0][0] + 18.0)).abs() < 1e-4);
    assert!((shifted[1][1] - mb_inertia[1][1]).abs() < 1e-4);
    assert!((shifted[2][2] - (mb_inertia[2][2] + 18.0)).abs() < 1e-4);
    assert_eq!(msd.remaining(), 0);

    let mut hw = Enc::new();
    hw.u8(STATELESS_OP_HULL_WRAP_CHECK);
    hw.u32(vc);
    for v in &verts {
        hw.v3(v[0], v[1], v[2]);
    }
    hw.f32(0.05);
    hw.f32(1e-4);
    let hw_out = stateless_ok(&hw.0);
    assert_eq!(hw_out, vec![1]);

    for subop in 1u8..=8 {
        let mut hl = Enc::new();
        hl.u8(STATELESS_OP_HULL_LANES_OP);
        hl.u8(subop);
        hl.u32(vc);
        for v in &verts {
            hl.v3(v[0], v[1], v[2]);
        }
        match subop {
            1 => {
                hl.v3(1.0, 2.0, 3.0);
                hl.quat_id();
                hl.v3(0.0, 1.0, 0.0);
            }
            2 => {
                hl.v3(1.0, 0.0, 0.0);
                hl.f32(0.5);
            }
            3 => {
                hl.v3(0.0, 1.0, 0.0);
                hl.f32(0.0);
                hl.f32(1e-3);
            }
            4 | 5 | 8 => {
                hl.v3(0.0, 1.0, 0.0);
            }
            6 => {
                hl.v3(1.0, 2.0, 3.0);
                hl.quat_id();
                hl.v3(0.0, 1.0, 0.0);
            }
            7 => {
                hl.v3(1.0, 2.0, 3.0);
                hl.quat_id();
            }
            _ => unreachable!(),
        }
        let res = stateless_ok(&hl.0);
        let mut rd = Dec::new(&res);
        match subop {
            1 => {
                let lo = rd.v3();
                let hi = rd.v3();
                let near = rd.f32();
                let far = rd.f32();
                assert!((lo[1] - 1.0).abs() < 1e-5 && (hi[1] - 3.0).abs() < 1e-5);
                assert!((near - 1.0).abs() < 1e-5 && (far - 3.0).abs() < 1e-5);
            }
            2 => {
                let c = rd.v3();
                assert!((c[0] - 0.5).abs() < 1e-5);
            }
            3 => {
                assert_eq!(rd.u8(), 1);
                assert_eq!(rd.u8(), 1);
            }
            4 | 8 => {
                assert!((rd.f32() + 1.0).abs() < 1e-5);
            }
            5 => {
                assert!((rd.f32() + 1.0).abs() < 1e-5);
                assert!((rd.f32() - 1.0).abs() < 1e-5);
            }
            6 => {
                assert!((rd.f32() - 1.0).abs() < 1e-5);
            }
            7 => {
                assert_eq!(rd.u32(), 8);
                for i in 0..8 {
                    let tv = rd.v3();
                    assert!((tv[0] - (verts[i][0] + 1.0)).abs() < 1e-5);
                }
            }
            _ => unreachable!(),
        }
        assert_eq!(rd.remaining(), 0);
    }

    let mut tm = Enc::new();
    tm.u8(STATELESS_OP_TERRAIN_MANIFOLD_BATCH);
    tm.u32(2);
    tm.v3(0.0, -1.0, 0.0);
    tm.u32(2);
    tm.v3(0.0, 0.0, 0.0);
    tm.f32(-0.2);
    tm.u32(1);
    tm.v3(1.0, 0.0, 0.0);
    tm.f32(-0.5);
    tm.u32(2);
    tm.u32(7);
    tm.bool(false);
    tm.v3(0.0, -1.0, 0.0);
    tm.u32(1);
    tm.v3(2.0, 0.0, 0.0);
    tm.f32(-0.8);
    tm.u32(3);
    tm.u32(8);
    tm.bool(false);
    let tm_out = stateless_ok(&tm.0);
    let mut tmd = Dec::new(&tm_out);
    assert!((tmd.f32() + 0.8).abs() < 1e-6);
    assert_eq!(tmd.u32(), 3);
    for _ in 0..3 {
        let _ = (tmd.v3(), tmd.u32(), tmd.f32());
    }
    assert_eq!(tmd.remaining(), 0);

    let mut hp = Enc::new();
    hp.u8(STATELESS_OP_HEIGHTFIELD_PATCH_OP);
    hp.u32(9);
    for _ in 0..9 {
        hp.f32(1.0);
    }
    hp.u32(3);
    hp.u32(3);
    hp.f32(0.0);
    hp.u32(0);
    hp.u32(2);
    hp.u32(0);
    hp.u32(2);
    hp.v3(1.0, 1.0, 1.0);
    hp.bool(false);
    hp.bool(true);
    hp.v3(-10.0, -10.0, -10.0);
    hp.v3(10.0, 10.0, 10.0);
    hp.v3(0.0, 0.0, 0.0);
    let hp_out = stateless_ok(&hp.0);
    let mut hpd = Dec::new(&hp_out);
    let lo = hpd.v3();
    let hi = hpd.v3();
    assert_eq!(lo, [0.0, 1.0, 0.0]);
    assert_eq!(hi, [2.0, 1.0, 2.0]);
    let tri_n = hpd.u32();
    assert_eq!(tri_n, 8);
    for _ in 0..tri_n {
        let _ = (hpd.v3(), hpd.v3(), hpd.v3(), hpd.u32());
    }
    assert_eq!(hpd.remaining(), 0);

    let mut tb = Enc::new();
    tb.u8(STATELESS_OP_TREE_PATH_BATCH);
    tb.u8(0);
    tb.u32(2);
    tb.v3(0.0, -1.0, -1.0);
    tb.v3(1.0, 1.0, 1.0);
    tb.i32(10);
    tb.v3(5.0, -1.0, -1.0);
    tb.v3(6.0, 1.0, 1.0);
    tb.i32(20);
    tb.v3(-2.0, 0.0, 0.0);
    tb.v3(8.0, 0.0, 0.0);
    tb.v3(0.0, 0.0, 0.0);
    tb.f32(1.0);
    let tb_out = stateless_ok(&tb.0);
    let mut tbd = Dec::new(&tb_out);
    let tn = tbd.u32();
    assert_eq!(tn, 2);
    let mut got = vec![tbd.i32(), tbd.i32()];
    got.sort();
    assert_eq!(got, vec![10, 20]);
    assert_eq!(tbd.remaining(), 0);

    let mut tc = Enc::new();
    tc.u8(STATELESS_OP_TREE_PATH_BATCH);
    tc.u8(1);
    let th = Dec::new(&stateless_ok(&tc.0)).u64();
    assert_ne!(th, 0);

    let mut ti = Enc::new();
    ti.u8(STATELESS_OP_TREE_PATH_BATCH);
    ti.u8(3);
    ti.u64(th);
    ti.v3(0.0, -1.0, -1.0);
    ti.v3(1.0, 1.0, 1.0);
    ti.i32(42);
    let ti_out = stateless_ok(&ti.0);
    let mut tid = Dec::new(&ti_out);
    let leaf = tid.i32();
    let root = tid.i32();
    assert_eq!(leaf, root);

    let mut tnxt = Enc::new();
    tnxt.u8(STATELESS_OP_TREE_PATH_BATCH);
    tnxt.u8(10);
    tnxt.u64(th);
    tnxt.i32(root);
    tnxt.v3(-2.0, 0.0, 0.0);
    tnxt.v3(2.0, 0.0, 0.0);
    tnxt.v3(0.0, 0.0, 0.0);
    tnxt.f32(1.0);
    let tnxt_out = stateless_ok(&tnxt.0);
    let mut tnd = Dec::new(&tnxt_out);
    assert_eq!(tnd.i32(), -1);
    assert_eq!(tnd.u8(), 1);
    assert_eq!(tnd.i32(), 42);
    assert_eq!(tnd.remaining(), 0);

    let mut td = Enc::new();
    td.u8(STATELESS_OP_TREE_PATH_BATCH);
    td.u8(2);
    td.u64(th);
    assert_eq!(stateless_ok(&td.0), vec![1]);

    let mut pd = Enc::new();
    pd.u8(STATELESS_OP_PROXY_DISTANCE);
    pd.u8(1);
    pd.v3(0.0, 0.1, 0.18926);
    pd.v3(0.0, 0.22932, -0.18926);
    pd.f32(0.0);
    pd.u8(3);
    pd.v3(50.0, 0.05, 50.0);
    pd.v3(0.0, 0.0, 0.0);
    pd.quat_id();
    let pd_out = stateless_ok(&pd.0);
    let mut pdd = Dec::new(&pd_out);
    assert_eq!(pdd.u8(), 0);
    assert!((pdd.f32() - 0.05).abs() < 1e-3);
    let pa = pdd.v3();
    let pb = pdd.v3();
    let _pn = pdd.v3();
    let _it = pdd.u32();
    assert!((pa[1] - 0.1).abs() < 1e-3);
    assert!((pb[1] - 0.05).abs() < 1e-3);
    assert_eq!(pdd.remaining(), 0);
}

#[test]
fn deformable_step_without_colliders_matches_the_general_path() {
    for kind in 0..5u8 {
        for pinned in [false, true] {
            let run = |zero_accelerations: bool| {
                let mut spec = Enc::new();
                spec.deformable_spec(kind, [0.0, 0.0, 0.0], [1.0, 1.0, 0.0], 24, false, pinned, 1.2);
                let mut out = vec![0u8; 8192];
                let mut out_len = 0;
                let handle = loom_physics_deformable_create(
                    spec.0.as_ptr(),
                    spec.0.len(),
                    out.as_mut_ptr(),
                    out.len(),
                    &mut out_len,
                );
                assert_ne!(handle, 0);
                let mut step = Enc::new();
                step.u32(1);
                step.u8(DEFORM_OP_STEP);
                step.u32(4);
                step.v3(0.0, -9.8, 0.0);
                step.bool(zero_accelerations);
                if zero_accelerations {
                    step.u32(128);
                    for _ in 0..128 {
                        step.v3(0.0, 0.0, 0.0);
                    }
                }
                step.u32(0);
                step.u32(0);
                step.bool(false);
                step.bool(true);
                for edge in [-0.75, -0.75, 0.75, 0.75] {
                    step.f32(edge);
                }
                step.bool(false);
                step.u32(0);
                let replies: Vec<Vec<u8>> =
                    (0..90).map(|_| deform_exec_ok(handle, &step.0)).collect();
                assert_eq!(loom_physics_deformable_destroy(handle), LOOM_PHYSICS_OK);
                replies
            };
            assert_eq!(run(false), run(true), "kind {kind} pinned {pinned}");
        }
    }
}
