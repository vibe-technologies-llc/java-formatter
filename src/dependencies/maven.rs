use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use super::{repository::Repositories, version};
use crate::maven::xml::{self, Element};

const MAX_PARENTS: usize = 16;
const MAX_INTERPOLATION: usize = 8;
const MAX_ARTIFACTS: usize = 4096;
const MAX_POM_BYTES: u64 = 8 * 1024 * 1024;
const JAR_TYPES: [&str; 4] = ["jar", "bundle", "maven-plugin", "ejb"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dependency {
    pub group: String,
    pub artifact: String,
    pub version: Option<String>,
    pub scope: Option<String>,
    pub kind: Option<String>,
    pub classifier: Option<String>,
    pub optional: bool,
}

impl Dependency {
    pub fn new(group: &str, artifact: &str, version: Option<&str>) -> Self {
        Self {
            group: group.to_owned(),
            artifact: artifact.to_owned(),
            version: version.map(str::to_owned),
            ..Self::default()
        }
    }

    fn key(&self) -> (String, String) {
        (self.group.clone(), self.artifact.clone())
    }

    fn is_jar(&self) -> bool {
        self.kind
            .as_deref()
            .is_none_or(|kind| JAR_TYPES.contains(&kind) || kind == "test-jar")
    }

    fn is_import(&self) -> bool {
        self.scope.as_deref() == Some("import") && self.kind.as_deref() == Some("pom")
    }

    fn classifier(&self) -> Option<&str> {
        match self.kind.as_deref() {
            Some("test-jar") => Some("tests"),
            _ => self.classifier.as_deref(),
        }
    }
}

#[derive(Debug, Default)]
struct Raw {
    group: Option<String>,
    artifact: String,
    version: Option<String>,
    packaging: Option<String>,
    parent: Option<Parent>,
    properties: Vec<(String, String)>,
    dependencies: Vec<Dependency>,
    managed: Vec<Dependency>,
}

#[derive(Debug)]
struct Parent {
    group: String,
    artifact: String,
    version: String,
    relative: Option<String>,
}

#[derive(Debug, Default)]
pub struct Model {
    pub group: String,
    pub artifact: String,
    pub packaging: String,
    properties: HashMap<String, String>,
    pub dependencies: Vec<Dependency>,
    pub managed: BTreeMap<(String, String), Dependency>,
}

pub struct Resolver<'r> {
    repositories: &'r Repositories,
    remote: HashMap<(String, String, String), Option<Rc<Model>>>,
    local: HashMap<PathBuf, Option<Rc<Model>>>,
}

impl<'r> Resolver<'r> {
    pub fn new(repositories: &'r Repositories) -> Self {
        Self {
            repositories,
            remote: HashMap::new(),
            local: HashMap::new(),
        }
    }

    pub fn repositories(&self) -> &'r Repositories {
        self.repositories
    }

    pub fn project(&mut self, pom: &Path) -> Option<Rc<Model>> {
        self.local_model(pom, 0)
    }

    pub fn remote_model(
        &mut self,
        group: &str,
        artifact: &str,
        version: &str,
    ) -> Option<Rc<Model>> {
        self.remote_at(group, artifact, version, 0)
    }

    fn remote_at(
        &mut self,
        group: &str,
        artifact: &str,
        version: &str,
        depth: usize,
    ) -> Option<Rc<Model>> {
        let key = (group.to_owned(), artifact.to_owned(), version.to_owned());

        if let Some(cached) = self.remote.get(&key) {
            return cached.clone();
        }

        self.remote.insert(key.clone(), None);

        let model = self
            .repositories
            .file(group, artifact, version, None, "pom")
            .and_then(|path| read_raw(&path))
            .and_then(|raw| self.build(&raw, None, depth))
            .map(Rc::new);

        self.remote.insert(key, model.clone());
        model
    }

    fn local_model(&mut self, path: &Path, depth: usize) -> Option<Rc<Model>> {
        let path = fs::canonicalize(path).ok()?;

        if let Some(cached) = self.local.get(&path) {
            return cached.clone();
        }

        self.local.insert(path.clone(), None);

        let raw = read_raw(&path)?;
        let model = self.build(&raw, path.parent(), depth).map(Rc::new);

        self.local.insert(path, model.clone());
        model
    }

    fn parent_model(
        &mut self,
        parent: &Parent,
        dir: Option<&Path>,
        depth: usize,
    ) -> Option<Rc<Model>> {
        if depth >= MAX_PARENTS {
            return None;
        }

        let local = dir.and_then(|dir| {
            let relative = dir.join(parent.relative.as_deref().unwrap_or("../pom.xml"));
            let pom = if relative.is_dir() {
                relative.join("pom.xml")
            } else {
                relative
            };

            pom.is_file()
                .then(|| self.local_model(&pom, depth + 1))
                .flatten()
                .filter(|model| model.group == parent.group && model.artifact == parent.artifact)
        });

        local
            .or_else(|| self.remote_at(&parent.group, &parent.artifact, &parent.version, depth + 1))
    }

    fn build(&mut self, raw: &Raw, dir: Option<&Path>, depth: usize) -> Option<Model> {
        let parent = raw
            .parent
            .as_ref()
            .and_then(|parent| self.parent_model(parent, dir, depth));
        let group = raw
            .group
            .clone()
            .or_else(|| raw.parent.as_ref().map(|parent| parent.group.clone()))?;
        let version = raw
            .version
            .clone()
            .or_else(|| raw.parent.as_ref().map(|parent| parent.version.clone()))
            .unwrap_or_default();
        let mut properties = parent
            .as_ref()
            .map_or_default(|parent| parent.properties.clone());

        properties.extend(raw.properties.iter().cloned());

        for prefix in ["project.", "pom.", ""] {
            properties.insert(format!("{prefix}groupId"), group.clone());
            properties.insert(format!("{prefix}artifactId"), raw.artifact.clone());
            properties.insert(format!("{prefix}version"), version.clone());
        }

        if let Some(parent) = &raw.parent {
            properties.insert("project.parent.groupId".to_owned(), parent.group.clone());
            properties.insert("project.parent.version".to_owned(), parent.version.clone());
        }

        let mut model = Model {
            group: interpolate(&group, &properties),
            artifact: raw.artifact.clone(),
            packaging: raw.packaging.clone().unwrap_or_else(|| "jar".to_owned()),
            managed: parent
                .as_ref()
                .map_or_default(|parent| parent.managed.clone()),
            dependencies: Vec::new(),
            properties,
        };
        let mut imports = Vec::new();

        for managed in &raw.managed {
            let managed = model.interpolated(managed);

            if managed.is_import() {
                imports.push(managed);
            } else {
                model.managed.insert(managed.key(), managed);
            }
        }

        for import in imports {
            let Some(version) = import.version.as_deref().filter(|v| version::is_exact(v)) else {
                continue;
            };
            let Some(bom) = self.remote_at(&import.group, &import.artifact, version, depth + 1)
            else {
                continue;
            };

            for (key, entry) in &bom.managed {
                model
                    .managed
                    .entry(key.clone())
                    .or_insert_with(|| entry.clone());
            }
        }

        let mut dependencies: Vec<Dependency> = parent
            .as_ref()
            .map_or_default(|parent| parent.dependencies.clone());

        for declared in &raw.dependencies {
            let declared = model.interpolated(declared);

            dependencies.retain(|existing| existing.key() != declared.key());
            dependencies.push(declared);
        }

        for dependency in &mut dependencies {
            if let Some(managed) = model.managed.get(&dependency.key()) {
                if dependency.version.is_none() {
                    dependency.version.clone_from(&managed.version);
                }

                if dependency.scope.is_none() {
                    dependency.scope.clone_from(&managed.scope);
                }
            }
        }

        model.dependencies = dependencies;
        Some(model)
    }
}

impl Model {
    fn interpolated(&self, dependency: &Dependency) -> Dependency {
        let resolve = |text: &Option<String>| {
            text.as_deref()
                .map(|text| interpolate(text, &self.properties))
        };

        Dependency {
            group: interpolate(&dependency.group, &self.properties),
            artifact: interpolate(&dependency.artifact, &self.properties),
            version: resolve(&dependency.version),
            scope: resolve(&dependency.scope),
            kind: resolve(&dependency.kind),
            classifier: resolve(&dependency.classifier),
            optional: dependency.optional,
        }
    }
}

fn interpolate(text: &str, properties: &HashMap<String, String>) -> String {
    let mut current = text.to_owned();

    for _ in 0..MAX_INTERPOLATION {
        let Some(start) = current.find("${") else {
            break;
        };
        let Some(length) = current[start..].find('}') else {
            break;
        };

        let name = &current[start + 2..start + length];
        let Some(value) = properties.get(name) else {
            break;
        };

        current = format!(
            "{}{value}{}",
            &current[..start],
            &current[start + length + 1..]
        );
    }
    current
}

fn read_raw(path: &Path) -> Option<Raw> {
    if fs::metadata(path).ok()?.len() > MAX_POM_BYTES {
        return None;
    }

    let text = fs::read_to_string(path).ok()?;
    let document = xml::parse(&text, path).ok()?;
    let project = document
        .children
        .iter()
        .find_map(|node| node.as_element())
        .filter(|element| element.name == "project")?;

    Some(raw(project))
}

fn text(element: &Element, name: &str) -> Option<String> {
    element
        .child(name)
        .map(Element::text)
        .filter(|text| !text.is_empty())
}

fn elements(element: &Element) -> impl Iterator<Item = &Element> {
    element.children.iter().filter_map(|node| node.as_element())
}

fn dependencies(element: Option<&Element>) -> Vec<Dependency> {
    let Some(list) = element.and_then(|element| element.child("dependencies")) else {
        return Vec::new();
    };

    elements(list)
        .filter(|element| element.name == "dependency")
        .filter_map(|element| {
            Some(Dependency {
                group: text(element, "groupId")?,
                artifact: text(element, "artifactId")?,
                version: text(element, "version"),
                scope: text(element, "scope"),
                kind: text(element, "type"),
                classifier: text(element, "classifier"),
                optional: text(element, "optional").is_some_and(|value| value == "true"),
            })
        })
        .collect()
}

fn raw(project: &Element) -> Raw {
    let parent = project.child("parent").and_then(|parent| {
        Some(Parent {
            group: text(parent, "groupId")?,
            artifact: text(parent, "artifactId")?,
            version: text(parent, "version")?,
            relative: text(parent, "relativePath"),
        })
    });
    let properties = project.child("properties").map_or_default(|properties| {
        elements(properties)
            .map(|property| (property.name.clone(), property.text()))
            .collect()
    });

    Raw {
        group: text(project, "groupId"),
        artifact: text(project, "artifactId").unwrap_or_default(),
        version: text(project, "version"),
        packaging: text(project, "packaging"),
        parent,
        properties,
        dependencies: dependencies(Some(project)),
        managed: dependencies(project.child("dependencyManagement")),
    }
}

const DIRECT_SCOPES: [&str; 4] = ["compile", "provided", "runtime", "test"];
const TRANSITIVE_SCOPES: [&str; 2] = ["compile", "runtime"];
const SYSTEM_SCOPE: &str = "system";

#[derive(Debug, Default)]
pub struct Jars {
    pub paths: Vec<PathBuf>,
    pub complete: bool,
}

pub fn closure(
    resolver: &mut Resolver<'_>,
    roots: &[Dependency],
    managed: &BTreeMap<(String, String), Dependency>,
) -> Jars {
    let repositories = resolver.repositories();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut queue: VecDeque<(Dependency, bool)> = roots
        .iter()
        .map(|dependency| (dependency.clone(), true))
        .collect();
    let mut jars = Jars {
        paths: Vec::new(),
        complete: true,
    };

    while let Some((dependency, direct)) = queue.pop_front() {
        let scopes: &[&str] = if direct {
            &DIRECT_SCOPES
        } else {
            &TRANSITIVE_SCOPES
        };
        let scope = dependency.scope.as_deref().unwrap_or("compile");

        if seen.len() >= MAX_ARTIFACTS {
            jars.complete = false;
            continue;
        }

        if direct && scope == SYSTEM_SCOPE {
            jars.complete = false;
        }

        if (!direct && dependency.optional)
            || !scopes.contains(&scope)
            || dependency.is_import()
            || !seen.insert(dependency.key())
        {
            continue;
        }

        let pinned = managed
            .get(&dependency.key())
            .and_then(|managed| managed.version.clone())
            .or(dependency.version.clone())
            .filter(|version| version::is_exact(version));
        let extension = if dependency.is_jar() { "jar" } else { "pom" };

        let Some(version) = pinned
            .filter(|version| {
                repositories
                    .file(
                        &dependency.group,
                        &dependency.artifact,
                        version,
                        dependency.classifier(),
                        extension,
                    )
                    .is_some()
            })
            .or_else(|| repositories.newest(&dependency.group, &dependency.artifact, extension))
        else {
            jars.complete = false;
            continue;
        };

        if dependency.is_jar() {
            match repositories.file(
                &dependency.group,
                &dependency.artifact,
                &version,
                dependency.classifier(),
                "jar",
            ) {
                Some(jar) => jars.paths.push(jar),
                None => jars.complete = false,
            }
        }
        match resolver.remote_model(&dependency.group, &dependency.artifact, &version) {
            Some(model) => {
                for transitive in &model.dependencies {
                    queue.push_back((transitive.clone(), false));
                }
            }

            None => jars.complete = false,
        }
    }
    jars
}

pub fn project_jars(resolver: &mut Resolver<'_>, pom: &Path) -> Jars {
    let Some(model) = resolver.project(pom) else {
        return Jars::default();
    };

    closure(resolver, &model.dependencies, &model.managed)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn publish(root: &Path, group: &str, artifact: &str, version: &str, pom: &str) -> PathBuf {
        let dir = root
            .join(group.replace('.', "/"))
            .join(artifact)
            .join(version);

        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{artifact}-{version}.pom")), pom).unwrap();
        dir.join(format!("{artifact}-{version}.jar"))
    }

    fn names(jars: &[PathBuf]) -> Vec<String> {
        jars.iter()
            .map(|jar| jar.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn parents_properties_boms_and_transitive_dependencies_resolve() {
        let root = tempfile::tempdir().unwrap();
        let m2 = root.path().join("m2");
        let project = root.path().join("app");

        fs::create_dir_all(&project).unwrap();
        publish(
            &m2,
            "org.corp",
            "corp-parent",
            "3",
            "<project><groupId>org.corp</groupId><artifactId>corp-parent</artifactId><version>3</version><packaging>pom</packaging><properties><lib.version>2.1</lib.version></properties></project>",
        );
        publish(
            &m2,
            "org.bom",
            "bom",
            "1",
            "<project><groupId>org.bom</groupId><artifactId>bom</artifactId><version>1</version><packaging>pom</packaging><dependencyManagement><dependencies><dependency><groupId>org.api</groupId><artifactId>api</artifactId><version>5</version></dependency></dependencies></dependencyManagement></project>",
        );

        for (group, artifact, version, pom) in [
            (
                "org.lib",
                "lib",
                "2.1",
                "<project><groupId>org.lib</groupId><artifactId>lib</artifactId><version>2.1</version><dependencies><dependency><groupId>org.api</groupId><artifactId>api</artifactId></dependency><dependency><groupId>org.opt</groupId><artifactId>opt</artifactId><version>1</version><optional>true</optional></dependency><dependency><groupId>org.test</groupId><artifactId>deep-test</artifactId><version>1</version><scope>test</scope></dependency></dependencies></project>",
            ),
            (
                "org.api",
                "api",
                "4",
                "<project><groupId>org.api</groupId><artifactId>api</artifactId><version>4</version></project>",
            ),
            (
                "org.api",
                "api",
                "5",
                "<project><groupId>org.api</groupId><artifactId>api</artifactId><version>5</version></project>",
            ),
            (
                "org.opt",
                "opt",
                "1",
                "<project><groupId>org.opt</groupId><artifactId>opt</artifactId><version>1</version></project>",
            ),
            (
                "org.test",
                "deep-test",
                "1",
                "<project><groupId>org.test</groupId><artifactId>deep-test</artifactId><version>1</version></project>",
            ),
            (
                "org.test",
                "junit",
                "9",
                "<project><groupId>org.test</groupId><artifactId>junit</artifactId><version>9</version></project>",
            ),
        ] {
            let jar = publish(&m2, group, artifact, version, pom);

            fs::write(jar, b"").unwrap();
        }

        fs::write(
            project.join("pom.xml"),
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\"><parent><groupId>org.corp</groupId><artifactId>corp-parent</artifactId><version>3</version></parent><artifactId>app</artifactId><dependencyManagement><dependencies><dependency><groupId>org.bom</groupId><artifactId>bom</artifactId><version>1</version><type>pom</type><scope>import</scope></dependency></dependencies></dependencyManagement><dependencies><dependency><groupId>org.lib</groupId><artifactId>lib</artifactId><version>${lib.version}</version></dependency><dependency><groupId>org.test</groupId><artifactId>junit</artifactId><scope>test</scope></dependency><dependency><groupId>org.sys</groupId><artifactId>sys</artifactId><version>1</version><scope>system</scope></dependency></dependencies></project>",
        )
        .unwrap();

        let repositories = Repositories::new(Some(m2), None);
        let mut resolver = Resolver::new(&repositories);

        let jars = project_jars(&mut resolver, &project.join("pom.xml"));

        assert_eq!(
            names(&jars.paths),
            vec!["lib-2.1.jar", "junit-9.jar", "api-5.jar"]
        );
        assert!(!jars.complete);
    }

    #[test]
    fn a_missing_artifact_leaves_the_closure_incomplete() {
        let root = tempfile::tempdir().unwrap();
        let m2 = root.path().join("m2");
        let project = root.path().join("app");
        let jar = publish(
            &m2,
            "org.lib",
            "lib",
            "1",
            "<project><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1</version></project>",
        );

        fs::write(jar, b"").unwrap();
        fs::create_dir_all(&project).unwrap();

        let repositories = Repositories::new(Some(m2), None);
        let pom = |dependencies: &str| {
            fs::write(
                project.join("pom.xml"),
                format!(
                    "<project><groupId>app</groupId><artifactId>app</artifactId><version>1</version><dependencies>{dependencies}</dependencies></project>"
                ),
            )
            .unwrap();
            project_jars(&mut Resolver::new(&repositories), &project.join("pom.xml"))
        };
        let present = "<dependency><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1</version></dependency>";
        let missing = "<dependency><groupId>org.gone</groupId><artifactId>gone</artifactId><version>1</version></dependency>";

        assert!(pom(present).complete);
        assert!(!pom(&format!("{present}{missing}")).complete);
    }

    #[test]
    fn a_parent_cycle_ends() {
        let root = tempfile::tempdir().unwrap();
        let m2 = root.path().join("m2");

        publish(
            &m2,
            "org.loop",
            "a",
            "1",
            "<project><parent><groupId>org.loop</groupId><artifactId>a</artifactId><version>1</version></parent><artifactId>a</artifactId></project>",
        );

        let repositories = Repositories::new(Some(m2), None);
        let mut resolver = Resolver::new(&repositories);

        assert!(resolver.remote_model("org.loop", "a", "1").is_some());
    }
}
