use super::{
    Fields, LimitExceeded, Malformed, Object, Options, Result, Store, Unsupported, json::Value,
    math::*,
};
use std::ops::Range;
pub struct Instances {
    pub count: usize,
    pub translation: Option<usize>,
    pub rotation: Option<usize>,
    pub scale: Option<usize>,
}
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Range<usize>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub translation: V3,
    pub rotation: V4,
    pub scale: V3,
    pub weights: Option<Vec<f32>>,
    pub instances: Option<Instances>,
    pub hidden: bool,
    pub active: bool,
    pub global: Matrix,
}
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Matrix>,
    pub is_mirrored: bool,
}
pub struct Scene {
    pub nodes: Vec<Node>,
    pub children: Vec<usize>,
    pub order: Vec<usize>,
    pub ranks: Vec<usize>,
    pub skins: Vec<Skin>,
}
pub(super) fn sanitize(raw: Option<&str>, fallback: &str, max: usize) -> String {
    let mut name = String::new();
    if let Some(raw) = raw {
        for c in raw.chars() {
            let ch = if c < ' ' || matches!(c, '\u{7f}' | '/' | '\\') {
                '_'
            } else {
                c
            };
            if name.len() + ch.len_utf8() > max {
                break;
            }
            name.push(ch)
        }
    }
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name
    }
}
pub(super) fn scalar(v: &Value<'_>) -> Option<f32> {
    v.number()
        .filter(|v| v.abs() <= f32::MAX as f64)
        .map(|n| n as f32)
}
pub(super) fn vector<const N: usize>(v: &Value<'_>) -> Option<[f32; N]> {
    let a = v.array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (dest, n) in out.iter_mut().zip(a) {
        *dest = scalar(n)?
    }
    Some(out)
}
fn field<const N: usize>(
    o: &Object<'_>,
    name: &str,
    what: &str,
    default: [f32; N],
) -> Result<[f32; N]> {
    if let Some(v) = o.get(name) {
        vector(v).ok_or_else(|| Malformed(format!("{what} {name} is invalid")))
    } else {
        Ok(default)
    }
}
fn shared_root(joints: &[usize], nodes: &[Node], ranks: &[usize]) -> Option<usize> {
    let path = |joint: &usize| {
        let mut path: Vec<_> = std::iter::successors(Some(*joint), |&i| nodes[i].parent).collect();
        path.reverse();
        path
    };
    let first = path(joints.iter().min_by_key(|&&i| ranks[i])?);
    let last = path(joints.iter().max_by_key(|&&i| ranks[i])?);
    let shared = first.into_iter().zip(last).take_while(|(a, b)| a == b);
    shared.last().map(|(i, _)| i)
}
fn instances(o: &Object<'_>, i: usize, store: &Store<'_>) -> Result<Option<Instances>> {
    let Some(raw) = o
        .object("extensions")
        .and_then(|e| e.get("EXT_mesh_gpu_instancing"))
    else {
        return Ok(None);
    };
    let what = format!("node {i} EXT_mesh_gpu_instancing");
    let attrs = raw
        .object()
        .and_then(|ext| ext.object("attributes"))
        .filter(|a| !a.is_empty() && o.contains_key("mesh"))
        .ok_or_else(|| Malformed(format!("{what} requires a mesh and instance attributes")))?;
    if o.contains_key("skin") {
        return Err(Unsupported(format!("{what} with a skin is not supported")));
    }
    let mut size = None;
    for (key, v) in attrs {
        let a = v
            .index()
            .and_then(|i| store.accessors().get(i))
            .ok_or_else(|| Malformed(format!("{what} accessor is out of range")))?;
        if size.is_some_and(|n| n != a.count()) {
            return Err(Malformed(format!("{what} attribute counts differ")));
        }
        size = Some(a.count());
        let float = a.component == 5126 && !a.normalized;
        match key.as_ref() {
            "TRANSLATION" | "SCALE" => {
                if a.element() != "VEC3" || !float {
                    return Err(Malformed(format!("{what} {key} must be a float VEC3")));
                }
            }
            "ROTATION" => {
                if a.element() != "VEC4"
                    || !(float || a.normalized && matches!(a.component, 5120 | 5122))
                {
                    return Err(Malformed(format!("{what} ROTATION is invalid")));
                }
            }
            _ if key.starts_with('_') => {}
            _ => return Err(Malformed(format!("{what} has an unknown attribute"))),
        }
    }
    let count = size.ok_or_else(|| Malformed(format!("{what} has no attributes")))?;
    Ok(Some(Instances {
        count,
        translation: attrs.index("TRANSLATION"),
        rotation: attrs.index("ROTATION"),
        scale: attrs.index("SCALE"),
    }))
}
impl Scene {
    pub(super) fn new(root: &Object<'_>, store: &mut Store<'_>, options: Options) -> Result<Self> {
        let list = root.list("nodes", options.nodes)?;
        let count = list.len();
        let mut nodes = Vec::with_capacity(count);
        let mut children = Vec::with_capacity(count);
        let mut parents = vec![None; count];
        for (i, o) in list.into_iter().enumerate() {
            let start = children.len();
            let what = format!("node {i}");
            if let Some(raw) = o.get("children") {
                let arr = raw
                    .array()
                    .filter(|a| a.len() <= count)
                    .ok_or_else(|| Malformed(format!("{what} children are invalid")))?;
                for v in arr {
                    let c = v
                        .index()
                        .filter(|&k| k < count && k != i)
                        .ok_or_else(|| Malformed(format!("{what} child is out of range")))?;
                    if parents[c].replace(i).is_some() {
                        return Err(Malformed(format!("node {c} has more than one parent")));
                    }
                    children.push(c);
                }
            }
            let (translation, rotation, scale) = if o.contains_key("matrix") {
                decompose(matrix(&field(o, "matrix", &what, [0.; 16])?))
            } else {
                (
                    field(o, "translation", &what, [0.; 3])?,
                    normalized(field(o, "rotation", &what, IDENTITY[3])?),
                    field(o, "scale", &what, [1.; 3])?,
                )
            };
            let weights = o
                .get("weights")
                .map(|v| {
                    v.array()
                        .filter(|a| a.len() <= options.morph_targets)
                        .and_then(|a| a.iter().map(scalar).collect())
                        .ok_or_else(|| Malformed(format!("{what} weights are invalid")))
                })
                .transpose()?;
            let mesh = o.optional("mesh", usize::MAX, &what)?;
            let skin = o.optional("skin", usize::MAX, &what)?;
            let instances = instances(o, i, store)?;
            let name = sanitize(
                o.string("name"),
                &format!("node{i}"),
                options.limits.name_bytes,
            );
            let hidden = o
                .object("extensions")
                .and_then(|e| e.object("KHR_node_visibility"))
                .and_then(|v| v.boolean("visible"))
                == Some(false);
            nodes.push(Node {
                name,
                children: start..children.len(),
                mesh,
                skin,
                translation,
                rotation,
                scale,
                weights,
                instances,
                hidden,
                active: false,
                parent: None,
                global: IDENTITY,
            });
        }
        let length = |name: &str| {
            root.get(name)
                .and_then(|v| v.array())
                .map_or(0, |a| a.len())
        };
        let mesh_count = length("meshes");
        let skin_count = length("skins");
        for (i, n) in nodes.iter_mut().enumerate() {
            if n.mesh.is_some_and(|m| m >= mesh_count) {
                return Err(Malformed(format!("node {i} mesh is out of range")));
            }
            if n.skin.is_some_and(|s| s >= skin_count) {
                return Err(Malformed(format!("node {i} skin is out of range")));
            }
            n.parent = parents[i];
        }
        let mut order = Vec::with_capacity(count);
        let mut stack: Vec<_> = (0..count)
            .rev()
            .filter(|&i| parents[i].is_none())
            .map(|i| (i, 0usize))
            .collect();
        while let Some((i, depth)) = stack.pop() {
            order.push(i);
            if depth > options.node_depth {
                return Err(LimitExceeded(format!(
                    "node hierarchy is deeper than {}",
                    options.node_depth
                )));
            }
            let n = &nodes[i];
            let local = tqs(n.translation, n.rotation, n.scale);
            stack.extend(
                children[n.children.clone()]
                    .iter()
                    .rev()
                    .map(|&k| (k, depth + 1)),
            );
            nodes[i].global = if let Some(p) = parents[i] {
                if nodes[p].hidden {
                    nodes[i].hidden = true
                }
                product(&nodes[p].global, &local)
            } else {
                local
            }
        }
        if order.len() != count {
            return Err(Malformed("node hierarchy has a cycle".into()));
        }
        if nodes.iter().any(|n| !finite(&n.global)) {
            return Err(Malformed("node transforms are not finite".into()));
        }
        let scenes = root.list("scenes", 1024)?;
        if scenes.is_empty() {
            for n in &mut nodes {
                n.active = true
            }
        } else {
            let pick = root
                .optional("scene", scenes.len(), "document")?
                .unwrap_or(0);
            if let Some(raw) = scenes[pick].get("nodes") {
                let arr = raw
                    .array()
                    .filter(|a| a.len() <= count)
                    .ok_or_else(|| Malformed("scene nodes are invalid".into()))?;
                for v in arr {
                    let i = v
                        .index()
                        .filter(|&i| i < count)
                        .ok_or_else(|| Malformed("scene node is out of range".into()))?;
                    if parents[i].is_some() {
                        return Err(Malformed(format!("scene node {i} is not a root")));
                    }
                    nodes[i].active = true;
                }
            }
            for &i in &order {
                if let Some(p) = parents[i] {
                    nodes[i].active = nodes[p].active
                }
            }
        }
        root.list("meshes", options.limits.meshes.saturating_mul(4).max(1))?;
        root.list("materials", options.limits.materials)?;
        root.list("textures", options.images)?;
        root.list("images", options.images)?;
        let mut ranks = vec![0; count];
        for (rank, &i) in order.iter().enumerate() {
            ranks[i] = rank
        }
        let entries = root.list("skins", 1024)?;
        let mut skins = Vec::with_capacity(entries.len());
        for (i, o) in entries.iter().enumerate() {
            let joint_list = o
                .get("joints")
                .and_then(|v| v.array())
                .filter(|a| !a.is_empty() && a.len() <= options.limits.joints.max(1024))
                .ok_or_else(|| Malformed(format!("skin {i} joints are invalid")))?;
            let joints: Vec<_> = joint_list
                .iter()
                .map(|v| {
                    v.index()
                        .filter(|&j| j < count)
                        .ok_or_else(|| Malformed(format!("skin {i} joint is out of range")))
                })
                .collect::<Result<_>>()?;
            let inverse_bind = if let Some(k) = o.optional(
                "inverseBindMatrices",
                store.accessors().len(),
                &format!("skin {i}"),
            )? {
                if store.accessors()[k].count() < joints.len() {
                    return Err(Malformed(format!(
                        "skin {i} has fewer inverse bind matrices than joints"
                    )));
                }
                let floats =
                    store.floats(k, &["MAT4"], &format!("skin {i} inverseBindMatrices"))?;
                floats
                    .chunks_exact(16)
                    .take(joints.len())
                    .map(matrix)
                    .collect()
            } else {
                vec![IDENTITY; joints.len()]
            };
            let root = o.index("skeleton").filter(|&j| j < count);
            let root = root.or_else(|| shared_root(&joints, &nodes, &ranks));
            let is_mirrored = root.is_some_and(|j| is_mirrored(&nodes[j].global));
            skins.push(Skin {
                joints,
                inverse_bind,
                is_mirrored,
            });
        }
        Ok(Self {
            nodes,
            children,
            order,
            ranks,
            skins,
        })
    }
}
