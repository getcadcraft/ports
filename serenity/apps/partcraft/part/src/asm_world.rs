//! A JS `Map` as the placing builds it: insertion order kept, a second `set` of a key keeps its place. `World` is instance id → matrix.

use crate::vec::M4;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct OMap<T> {
    order: Vec<String>,
    at: HashMap<String, usize>,
    vals: Vec<T>,
}

impl<T> Default for OMap<T> {
    fn default() -> Self {
        OMap { order: Vec::new(), at: HashMap::new(), vals: Vec::new() }
    }
}

/// `Map(instance id → matrix)`.
pub type World = OMap<M4>;

impl<T: Clone> OMap<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn from_pairs(pairs: &[(String, T)]) -> Self {
        let mut w = Self::new();
        for (k, m) in pairs {
            w.set(k, m.clone());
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
    pub fn get(&self, id: &str) -> Option<&T> {
        self.at.get(id).and_then(|k| self.vals.get(*k))
    }
    pub fn set(&mut self, id: &str, m: T) {
        match self.at.get(id) {
            Some(k) => {
                if let Some(slot) = self.vals.get_mut(*k) {
                    *slot = m;
                }
            }
            None => {
                self.at.insert(id.to_string(), self.order.len());
                self.order.push(id.to_string());
                self.vals.push(m);
            }
        }
    }
    /// The entries in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &T)> {
        self.order.iter().zip(self.vals.iter())
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.order.iter()
    }
    pub fn to_pairs(&self) -> Vec<(String, T)> {
        self.iter().map(|(k, m)| (k.clone(), m.clone())).collect()
    }
}
