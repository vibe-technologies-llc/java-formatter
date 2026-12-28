use std::sync::Arc;

use super::{ClassInfo, Found};
use crate::java::packages::Members;

#[derive(Debug)]
pub enum Library {}

impl Library {
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        match *self {}
    }

    #[must_use]
    pub fn package_members(&self, _package: &str) -> Arc<Members> {
        match *self {}
    }

    #[must_use]
    pub fn class_info(&self, _binary: &str) -> Option<ClassInfo> {
        match *self {}
    }

    #[must_use]
    pub fn has_class(&self, _binary: &str) -> bool {
        match *self {}
    }

    #[must_use]
    pub fn lookup(&self, _qualified: &str) -> Option<Found> {
        match *self {}
    }
}

#[derive(Debug)]
pub enum Jdk {}

impl Jdk {
    #[must_use]
    pub fn members(&self, _package: &str) -> Option<Arc<Members>> {
        match *self {}
    }

    #[must_use]
    pub fn class_info(&self, _binary: &str) -> Option<ClassInfo> {
        match *self {}
    }
}
