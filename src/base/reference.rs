use std::{fmt, marker::PhantomData, num::NonZeroU64};

/// A nullable typed handle for an object stored by its owner.
pub struct Ref<T> {
    id: Option<NonZeroU64>,
    marker: PhantomData<fn() -> T>,
}

impl<T> Ref<T> {
    pub const fn null() -> Self {
        Self {
            id: None,
            marker: PhantomData,
        }
    }

    /// Check whether this handle contains an ID.
    pub const fn is_null(&self) -> bool {
        self.id.is_none()
    }

    pub(crate) const fn from_id(id: NonZeroU64) -> Self {
        Self {
            id: Some(id),
            marker: PhantomData,
        }
    }

    pub(crate) const fn id(self) -> Option<NonZeroU64> {
        self.id
    }
}

impl<T> Default for Ref<T> {
    fn default() -> Self {
        Self::null()
    }
}

impl<T> Copy for Ref<T> {}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Ref").field(&self.id).finish()
    }
}

impl<T> PartialEq for Ref<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Ref<T> {}
