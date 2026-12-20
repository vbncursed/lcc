//! Parsed form rules per catalog version.
//!
//! A catalog version never changes once imported, so its rules are parsed once.
//! The cache is small: normally only the active version (and now and then a
//! pinned older one for an assessment) is in use.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use crate::validate::FormRules;

const CAPACITY: usize = 4;

type Entries = VecDeque<(i64, Arc<FormRules>)>;

#[derive(Clone, Default)]
pub struct FormCache(Arc<Mutex<Entries>>);

impl FormCache {
    pub fn get(&self, version: i64) -> Option<Arc<FormRules>> {
        let q = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.iter()
            .find(|(v, _)| *v == version)
            .map(|(_, r)| r.clone())
    }

    pub fn put(&self, version: i64, rules: Arc<FormRules>) {
        let mut q = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.retain(|(v, _)| *v != version);
        if q.len() == CAPACITY {
            q.pop_front();
        }
        q.push_back((version, rules));
    }
}
