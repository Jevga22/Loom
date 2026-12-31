use super::{Node, Sink};
use loom_render::{drawing::SceneShader, scene_pictures::metal, shader_chain};

#[derive(Clone, PartialEq)]
pub(super) struct Shade(SceneShader);

impl Shade {
    pub(super) fn new(shader: &SceneShader) -> Self {
        Self(SceneShader { seconds: 0., moving: false, ..shader.clone() })
    }

    pub(super) fn list(&self, node: &Node) -> Option<metal::Draw> {
        let [_, _, width, height] = node.style.frame;
        shader_chain::list(&self.0, node.style.kind == 29, [width, height], node.style.args[5])
    }

    pub(super) fn send(&self, sink: Sink, context: usize, id: u64, node: &Node) -> bool {
        let list = self.list(node);
        let (bytes, words) = list.as_ref().map_or_else(Default::default, |list| (list.bytes(), metal::words(list.commands())));
        let instance = if node.resource_instance == 0 { node.instance } else { node.resource_instance };
        sink(context, 0, id, node.identity, instance, &node.style, bytes.as_ptr(), bytes.len(), words.as_ptr(), words.len())
    }
}
