mod class_info;
#[cfg(feature = "cli")]
pub(crate) mod classfile;
#[cfg(feature = "cli")]
mod gradle;
#[cfg(feature = "cli")]
mod jdk;
#[cfg(feature = "cli")]
pub(crate) mod library;
#[cfg(feature = "cli")]
mod maven;
#[cfg(feature = "cli")]
mod repository;
#[cfg(not(feature = "cli"))]
mod unavailable;
#[cfg(feature = "cli")]
mod version;

use std::sync::Arc;

pub use self::class_info::{ClassInfo, Nested};
#[cfg(not(feature = "cli"))]
pub use self::unavailable::{Jdk, Library};
#[cfg(feature = "cli")]
pub use self::{
    jdk::Jdk,
    library::{Library, project_dir},
    repository::Repositories,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Elements(Arc<[String]>),
    Conflicting,
}
