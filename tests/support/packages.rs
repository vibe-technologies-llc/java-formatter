use std::sync::Arc;

use java_formatter::{
    dependencies::{Jdk, Library},
    java::packages::{Access, Members, Packages, Reach, SourceTypes},
};

const JDK: [(&str, &[&str]); 4] = [
    ("java.lang", &["Integer", "Object", "Override", "String"]),
    ("java.util", &["ArrayList", "Date", "List", "Map", "Set"]),
    ("java.awt", &["Color", "List", "Point"]),
    ("java.sql", &["Date", "Time"]),
];
const LIBRARY: [&str; 4] = [
    "package lib.a;\npublic class Alpha {}\n",
    "package lib.a;\npublic class Beta {}\n",
    "package lib.a;\npublic class Date {}\n",
    "package lib.a;\nclass Hidden {}\n",
];

pub fn universe(sources: &[&str]) -> Packages {
    let jdk = Jdk::from_packages(JDK.iter().map(|(package, names)| {
        let members: Members = names
            .iter()
            .map(|name| ((*name).to_owned(), Access::Public))
            .collect();

        ((*package).to_owned(), members)
    }));
    let types = SourceTypes::from_sources(LIBRARY.iter().chain(sources).copied());

    Packages::new(
        vec![(Arc::new(types), Reach::Visible)],
        Some(Arc::new(Library::from_jars(Vec::new()))),
        Some(Arc::new(jdk)),
        false,
    )
}
