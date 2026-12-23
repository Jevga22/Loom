use gpui_renderer_metal::EffectRenderer;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLCommandBuffer, MTLResource, MTLTexture};
use safer_ffi::{layout::Opaque, prelude::*};
use std::{cell::RefCell, panic::AssertUnwindSafe};

thread_local! {
    static RENDERER: RefCell<Option<EffectRenderer>> = const { RefCell::new(None) };
}

#[ffi_export]
pub fn loom_gpui_glass_encode(
    commands: &Opaque<ProtocolObject<dyn MTLCommandBuffer>>,
    frame: &Opaque<ProtocolObject<dyn MTLTexture>>,
    program: c_slice::Ref<'_, u8>,
) -> bool {
    std::panic::catch_unwind(AssertUnwindSafe(|| encode(commands, frame, &program)))
        .unwrap_or(false)
}

#[ffi_export]
pub fn loom_gpui_glass_warm(
    commands: &Opaque<ProtocolObject<dyn MTLCommandBuffer>>,
    frame: &Opaque<ProtocolObject<dyn MTLTexture>>,
    program: c_slice::Ref<'_, u8>,
) -> bool {
    std::panic::catch_unwind(AssertUnwindSafe(|| warm(commands, frame, &program)))
        .unwrap_or(false)
}

fn warm(
    commands: &ProtocolObject<dyn MTLCommandBuffer>,
    frame: &ProtocolObject<dyn MTLTexture>,
    program: &[u8],
) -> bool {
    super::decode::decode(program, &mut super::cache::Cache::default()).is_some_and(|effect| {
        RENDERER.with_borrow_mut(|renderer| {
            renderer
                .get_or_insert_with(|| EffectRenderer::new(&frame.device()))
                .encode(&effect, frame, commands)
                .is_ok()
        })
    })
}

fn encode(
    commands: &ProtocolObject<dyn MTLCommandBuffer>,
    frame: &ProtocolObject<dyn MTLTexture>,
    program: &[u8],
) -> bool {
    let Some(effect) = super::decode(program) else {
        eprintln!(
            "Loom GPUI glass: rejected a program of {} bytes",
            program.len()
        );
        return false;
    };
    let result = RENDERER.with_borrow_mut(|renderer| {
        renderer
            .get_or_insert_with(|| EffectRenderer::new(&frame.device()))
            .encode(&effect, frame, commands)
    });
    if let Err(error) = &result {
        eprintln!("Loom GPUI glass: {error:#}");
    }
    result.is_ok()
}
