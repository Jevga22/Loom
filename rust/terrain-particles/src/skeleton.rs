use crate::Error;
use crate::rig::LocalPose;
use crate::rig_math::{Mat4, compose, multiply};
use std::ops::Range;

#[derive(Debug)]
pub struct Skeleton {
    parent: Vec<Option<usize>>,
    order: Vec<usize>,
    subtrees: Vec<Range<usize>>,
}

impl Skeleton {
    pub fn new(parent: &[Option<usize>]) -> Result<Self, Error> {
        let count = parent.len();
        let mut first_child = vec![None; count];
        let mut next_sibling = vec![None; count];
        for (i, &p) in parent.iter().enumerate().rev() {
            if let Some(p) = p {
                let first = first_child.get_mut(p).ok_or(Error::InvalidData)?;
                next_sibling[i] = first.replace(i);
            }
        }
        let mut order = Vec::with_capacity(count);
        let mut subtrees = vec![0..0; count];
        let mut path = Vec::new();
        for (root, p) in parent.iter().enumerate() {
            if p.is_some() {
                continue;
            }
            let mut visit = Some(root);
            while let Some(j) = visit {
                subtrees[j].start = order.len();
                order.push(j);
                path.push(j);
                visit = first_child[j];
                while visit.is_none() {
                    let Some(done) = path.pop() else { break };
                    subtrees[done].end = order.len();
                    visit = next_sibling[done];
                }
            }
        }
        if order.len() != count {
            return Err(Error::InvalidData);
        }
        Ok(Self {
            parent: parent.to_vec(),
            order,
            subtrees,
        })
    }

    pub fn parents(&self) -> &[Option<usize>] {
        &self.parent
    }

    pub fn parent(&self, joint: usize) -> Option<usize> {
        self.parent[joint]
    }

    pub fn order(&self) -> &[usize] {
        &self.order
    }

    #[inline]
    pub fn subtree(&self, joint: usize) -> Range<usize> {
        self.subtrees[joint].clone()
    }

    #[inline]
    pub(crate) fn compose_joint(&self, joint: usize, local: &[LocalPose], global: &mut [Mat4]) {
        let local = local[joint];
        let matrix = compose(local.translation, local.rotation, local.scale);
        global[joint] = match self.parent[joint] {
            Some(p) => multiply(global[p], matrix),
            None => matrix,
        };
    }

    pub fn compose(&self, range: Range<usize>, local: &[LocalPose], global: &mut [Mat4]) {
        for &joint in &self.order[range] {
            self.compose_joint(joint, local, global);
        }
    }
}
