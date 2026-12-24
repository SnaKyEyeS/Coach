//! What the drivers of several devices have in common, for devices that work together and
//! are connected one by one.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// A store with one value of each type. A family of drivers keeps what its devices have
/// to know of each other in a type of its own; whoever hands the store on needs to know
/// nothing of it. Clones are the same store.
#[derive(Debug, Clone, Default)]
pub struct Shared(Arc<Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>>);

impl Shared {
    /// The value of this type, made when it is first asked for.
    #[must_use]
    pub fn get<T: Any + Send + Sync + Default>(&self) -> Arc<T> {
        let mut values = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let value = values
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Arc::new(T::default()));
        // It is of the type that it is filed under.
        Arc::clone(value).downcast().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU8, AtomicU16, Ordering};

    use super::*;

    #[test]
    fn clones_share_one_value_of_each_type() {
        let store = Shared::default();
        store.get::<AtomicU8>().store(7, Ordering::Relaxed);
        store.get::<AtomicU16>().store(9, Ordering::Relaxed);
        let clone = store.clone();
        assert_eq!(clone.get::<AtomicU8>().load(Ordering::Relaxed), 7);
        assert_eq!(clone.get::<AtomicU16>().load(Ordering::Relaxed), 9);
        let other = Shared::default();
        assert_eq!(other.get::<AtomicU8>().load(Ordering::Relaxed), 0);
    }
}
