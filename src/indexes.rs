use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rayon::prelude::*;

use crate::{
    Context, FileKind, Style,
    config::WildcardImports,
    dependencies::{Jdk, Library, Repositories, project_dir},
    java::{
        index::{AnnotationIndex, source_root},
        packages::{Packages, SourceTypes},
        source_tree::related_roots,
    },
};

type ScopeKey = (PathBuf, Option<PathBuf>);

#[derive(Debug)]
struct Wanted {
    path: PathBuf,
    root: PathBuf,
    project: Option<PathBuf>,
    annotations: bool,
    dependency_annotations: bool,
    wildcards: bool,
}

#[derive(Debug, Default)]
pub struct Indexes {
    roots: HashMap<PathBuf, PathBuf>,
    built: HashMap<PathBuf, AnnotationIndex>,
    projects: HashMap<PathBuf, PathBuf>,
    libraries: HashMap<PathBuf, Arc<Library>>,
    scopes: HashMap<PathBuf, ScopeKey>,
    packages: HashMap<ScopeKey, Packages>,
    empty: AnnotationIndex,
}

impl Indexes {
    #[must_use]
    pub fn build(files: &[PathBuf], style: impl Fn(&Path) -> Option<Style> + Sync) -> Self {
        let wanted: Vec<Wanted> = files
            .par_iter()
            .filter_map(|path| {
                let style = style(path)?;
                let annotations = wants_index(path, &style);
                let wildcards = wants_packages(path, &style);

                if !annotations && !wildcards {
                    return None;
                }

                let source = fs::read_to_string(path).ok()?;
                let dependency_annotations = annotations && style.java.dependency_annotations;
                let project = (dependency_annotations || wildcards)
                    .then(|| project_dir(path))
                    .flatten();

                Some(Wanted {
                    path: path.clone(),
                    root: source_root(path, &source),
                    project,
                    annotations,
                    dependency_annotations,
                    wildcards,
                })
            })
            .collect();
        let roots: HashMap<PathBuf, PathBuf> = wanted
            .iter()
            .filter(|wanted| wanted.annotations)
            .map(|wanted| (wanted.path.clone(), wanted.root.clone()))
            .collect();
        let projects: HashMap<PathBuf, PathBuf> = wanted
            .iter()
            .filter(|wanted| wanted.dependency_annotations)
            .filter_map(|wanted| Some((wanted.path.clone(), wanted.project.clone()?)))
            .collect();
        let scopes: HashMap<PathBuf, ScopeKey> = wanted
            .iter()
            .filter(|wanted| wanted.wildcards)
            .map(|wanted| {
                (
                    wanted.path.clone(),
                    (wanted.root.clone(), wanted.project.clone()),
                )
            })
            .collect();
        let distinct: BTreeSet<&PathBuf> = roots.values().collect();
        let built = distinct
            .into_par_iter()
            .map(|root| (root.clone(), AnnotationIndex::build(root)))
            .collect();
        let repositories = Repositories::from_env();

        let distinct: BTreeSet<&PathBuf> = projects
            .values()
            .chain(scopes.values().filter_map(|(_, project)| project.as_ref()))
            .collect();

        let libraries: HashMap<PathBuf, Arc<Library>> = distinct
            .into_par_iter()
            .map(|project| {
                (
                    project.clone(),
                    Arc::new(Library::for_project(project, &repositories)),
                )
            })
            .collect();
        let packages = build_packages(scopes.values().collect(), &libraries);

        Self {
            roots,
            built,
            projects,
            libraries,
            scopes,
            packages,
            empty: AnnotationIndex::default(),
        }
    }

    #[must_use]
    pub fn context(&self, path: &Path, allow_errors: bool) -> Context<'_> {
        Context {
            annotations: self
                .roots
                .get(path)
                .and_then(|root| self.built.get(root))
                .unwrap_or(&self.empty),
            library: self
                .projects
                .get(path)
                .and_then(|project| self.libraries.get(project))
                .map(Arc::as_ref),
            packages: self.scopes.get(path).and_then(|key| self.packages.get(key)),
            allow_errors,
            lines: None,
        }
    }
}

pub(crate) fn build_packages(
    keys: BTreeSet<&ScopeKey>,
    libraries: &HashMap<PathBuf, Arc<Library>>,
) -> HashMap<ScopeKey, Packages> {
    if keys.is_empty() {
        return HashMap::new();
    }

    let jdk = Jdk::locate().map(Arc::new);
    let related: HashMap<&PathBuf, _> = keys
        .iter()
        .map(|(root, _)| (root, related_roots(root)))
        .collect();
    let directories: BTreeSet<&PathBuf> = related
        .values()
        .flat_map(|related| related.roots.iter().map(|(dir, _)| dir))
        .collect();
    let scans: HashMap<PathBuf, Arc<SourceTypes>> = directories
        .into_par_iter()
        .map(|dir| (dir.clone(), Arc::new(SourceTypes::scan(dir))))
        .collect();

    keys.into_iter()
        .map(|key| {
            let (root, project) = key;
            let related = &related[root];
            let sources = related
                .roots
                .iter()
                .filter_map(|(dir, reach)| Some((Arc::clone(scans.get(dir)?), *reach)))
                .collect();
            let library = project
                .as_ref()
                .and_then(|project| libraries.get(project))
                .cloned();

            (
                key.clone(),
                Packages::new(sources, library, jdk.clone(), related.foreign),
            )
        })
        .collect()
}

fn wants_index(path: &Path, style: &Style) -> bool {
    style.java.sort_annotation_elements && FileKind::detect(path) == Some(FileKind::Java)
}

pub(crate) fn wants_packages(path: &Path, style: &Style) -> bool {
    style.java.wildcard_imports != WildcardImports::Preserve
        && FileKind::detect(path) == Some(FileKind::Java)
}
