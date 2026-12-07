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
const LIBRARY: [&str; 8] = [
    "package lib.a;\npublic class Alpha {}\n",
    "package lib.a;\npublic class Beta {}\n",
    "package lib.a;\npublic class Date {}\n",
    "package lib.a;\nclass Hidden {}\n",
    "package lib.a;\npublic class Statics extends Base implements Mixin {\n    public static class Point {}\n    public class Set {}\n    static class Map {}\n    private static class Color {}\n}\n",
    "package lib.a;\npublic class Base {\n    public static class Color {}\n    public interface Time {}\n}\n",
    "package lib.a;\ninterface Mixin {\n    class List {}\n}\n",
    "package lib.b;\npublic class Orphan extends gone.Missing {\n    public static class Map {}\n}\n",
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
