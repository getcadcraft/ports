//! The placed world of an assembly as the 0.17 placing builds it: instance id → matrix, in the order the JS `Map` holds them (a
//! second `set` of an id keeps its place).

use crate::vec::M4;
use std::collections::HashMap;

/// `Map(instance id → matrix)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    order: Vec<String>,
    at: HashMap<String, usize>,
    mats: Vec<M4>,
}

impl World {
    pub fn new() -> World {
        World::default()
    }
    pub fn from_pairs(pairs: &[(String, M4)]) -> World {
        let mut w = World::new();
        for (k, m) in pairs {
            w.set(k, *m);
        }
        w
    }
    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
    pub fn has(&self, id: &str) -> bool {
        self.at.contains_key(id)
    }
    pub fn get(&self, id: &str) -> Option<&M4> {
        self.at.get(id).and_then(|k| self.mats.get(*k))
    }
    pub fn set(&mut self, id: &str, m: M4) {
        match self.at.get(id) {
            Some(k) => {
                if let Some(slot) = self.mats.get_mut(*k) {
                    *slot = m;
                }
            }
            None => {
                self.at.insert(id.to_string(), self.order.len());
                self.order.push(id.to_string());
                self.mats.push(m);
            }
        }
    }
    /// The entries in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &M4)> {
        self.order.iter().zip(self.mats.iter())
    }
    pub fn to_pairs(&self) -> Vec<(String, M4)> {
        self.iter().map(|(k, m)| (k.clone(), *m)).collect()
    }
}
