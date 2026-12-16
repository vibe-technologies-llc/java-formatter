use std::{
    env, fs,
    path::{Path, PathBuf},
};

use super::version;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repositories {
    maven: Option<PathBuf>,
    gradle: Option<PathBuf>,
}

impl Repositories {
    pub fn new(maven: Option<PathBuf>, gradle: Option<PathBuf>) -> Self {
        Self { maven, gradle }
    }

    pub fn from_env() -> Self {
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let gradle_home = env::var_os("GRADLE_USER_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".gradle")));

        Self {
            maven: home.map(|home| home.join(".m2").join("repository")),
            gradle: gradle_home.map(|home| home.join("caches/modules-2/files-2.1")),
        }
    }

    fn maven_dir(&self, group: &str, artifact: &str) -> Option<PathBuf> {
        if !is_segment(group) || !is_segment(artifact) {
            return None;
        }

        let mut dir = self.maven.clone()?;

        dir.extend(group.split('.'));
        dir.push(artifact);
        Some(dir)
    }

    fn gradle_dir(&self, group: &str, artifact: &str) -> Option<PathBuf> {
        if !is_segment(group) || !is_segment(artifact) {
            return None;
        }
        Some(self.gradle.as_ref()?.join(group).join(artifact))
    }

    pub fn versions(&self, group: &str, artifact: &str) -> Vec<String> {
        let mut versions: Vec<String> = [
            self.maven_dir(group, artifact),
            self.gradle_dir(group, artifact),
        ]
        .into_iter()
        .flatten()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();

        versions.sort_by(|left, right| version::compare(left, right).then(left.cmp(right)));
        versions.dedup();
        versions
    }

    pub fn newest(&self, group: &str, artifact: &str, extension: &str) -> Option<String> {
        self.versions(group, artifact)
            .into_iter()
            .rev()
            .find(|candidate| {
                self.file(group, artifact, candidate, None, extension)
                    .is_some()
            })
    }

    pub fn file(
        &self,
        group: &str,
        artifact: &str,
        version: &str,
        classifier: Option<&str>,
        extension: &str,
    ) -> Option<PathBuf> {
        if !is_segment(group) || !is_segment(artifact) || !is_segment(version) {
            return None;
        }

        let name = match classifier {
            Some(classifier) if is_segment(classifier) => {
                format!("{artifact}-{version}-{classifier}.{extension}")
            }

            Some(_) => return None,
            None => format!("{artifact}-{version}.{extension}"),
        };
        let in_maven = self
            .maven_dir(group, artifact)
            .map(|dir| dir.join(version).join(&name))
            .filter(|path| path.is_file());

        in_maven.or_else(|| {
            let dir = self.gradle_dir(group, artifact)?.join(version);
            let mut hashes: Vec<PathBuf> = fs::read_dir(dir)
                .ok()?
                .filter_map(Result::ok)
                .map(|entry| entry.path().join(&name))
                .filter(|path| path.is_file())
                .collect();

            hashes.sort();
            hashes.into_iter().next()
        })
    }
}

fn is_segment(text: &str) -> bool {
    !text.is_empty()
        && text != "."
        && text != ".."
        && !text.contains(['/', '\\', '\0'])
        && !Path::new(text).is_absolute()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_layouts_are_searched_and_the_newest_version_wins() {
        let root = tempfile::tempdir().unwrap();
        let maven = root.path().join("m2");
        let gradle = root.path().join("gradle");
        let in_maven = maven.join("org/example/lib/1.2.0/lib-1.2.0.jar");
        let in_gradle = gradle.join("org.example/lib/1.10.0/0a1b/lib-1.10.0.jar");

        for path in [&in_maven, &in_gradle] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }

        fs::create_dir_all(maven.join("org/example/lib/2.0.0")).unwrap();

        let repositories = Repositories::new(Some(maven), Some(gradle));

        assert_eq!(
            repositories.versions("org.example", "lib"),
            vec!["1.2.0", "1.10.0", "2.0.0"]
        );
        assert_eq!(
            repositories.newest("org.example", "lib", "jar").as_deref(),
            Some("1.10.0")
        );
        assert_eq!(
            repositories.file("org.example", "lib", "1.2.0", None, "jar"),
            Some(in_maven)
        );
        assert_eq!(
            repositories.file("org.example", "lib", "1.10.0", None, "jar"),
            Some(in_gradle)
        );
        assert_eq!(
            repositories.file("org.example", "lib", "../1.2.0", None, "jar"),
            None
        );
    }
}
