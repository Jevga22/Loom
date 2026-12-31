#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, find, keep};
use loom_render::context::{
    bitmap::{self, BitmapContext},
    codec::{Reader, Writer},
};
use std::sync::Mutex;

pub(crate) fn render(packet: &[u8]) -> LoomBridgeAnswer {
    bytes(|| dispatch(packet))
}

fn dispatch(packet: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Reader::new(packet);
    match reader.u8()? {
        0 => bitmap::render_packet(&mut reader),
        1 => query_state(&mut reader),
        _ => None,
    }
}

fn query_state(reader: &mut Reader<'_>) -> Option<Vec<u8>> {
    let requested_id = reader.u64()?;
    let width = reader.u32()? as usize;
    let height = reader.u32()? as usize;
    let (handle_id, handle) = if requested_id == 0 {
        let ctx = BitmapContext::new(width, height, true, false)?;
        let answer = keep(|_: &Mutex<BitmapContext>| 0, || Some(Mutex::new(ctx)));
        if answer.state != crate::DONE || answer.id == 0 {
            return None;
        }
        (answer.id, find::<Mutex<BitmapContext>>(answer.id)?)
    } else {
        (requested_id, find::<Mutex<BitmapContext>>(requested_id)?)
    };
    let mut guard = handle.lock().ok()?;
    if bitmap::apply_ops(&mut guard, reader, &[]).is_none() {
        drop(guard);
        if requested_id == 0 {
            crate::free(handle_id);
        }
        return None;
    }
    let mut out = Writer::with_capacity(144);
    out.u64(handle_id);
    bitmap::write_query_state(&guard, &mut out);
    Some(out.into_bytes())
}
