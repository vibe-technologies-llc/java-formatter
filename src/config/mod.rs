mod editorconfig;
pub mod import;
pub mod layers;
pub mod presets;
pub mod schema;
mod style;

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;

use self::{editorconfig::EditorConfig, layers::env_layer};
pub use self::{
    layers::{ConfigFile, Layer, Resolved},
    presets::Preset,
    style::{
        AnnotationOrder, ArgumentWrapping, EmptyBody, GradleStyle, JavaStyle, LineEnding,
        LocalAnnotations, MavenStyle, OperatorPosition, Style, TrailingCommas, UnbracedBody,
        WildcardImports,
    },
};
use crate::error::{Error, Result};

pub const CONFIG_NAMES: [&str; 2] = ["java-formatter.toml", ".java-formatter.toml"];
pub const EDITORCONFIG: &str = ".editorconfig";

#[derive(Debug, Default)]
pub struct Options {
    pub no_config: bool,
    pub config_file: Option<PathBuf>,
    pub global_file: Option<PathBuf>,
    pub env: Layer,
    pub cli: Layer,
}

impl Options {
    pub fn from_process(no_config: bool, config_file: Option<PathBuf>, cli: Layer) -> Result<Self> {
        Ok(Self {
            no_config,
            config_file,
            global_file: global_config_path(|name| env::var_os(name).map(PathBuf::from)),
            env: env_layer(|name| env::var(name).ok())?,
            cli,
        })
    }
}

pub fn global_config_path(lookup: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if let Some(path) = lookup("JAVA_FORMATTER_CONFIG") {
        return Some(path);
    }

    let base = lookup("XDG_CONFIG_HOME")
        .filter(|path| path.is_absolute())
        .or_else(|| lookup("HOME").map(|home| home.join(".config")))?;
    Some(base.join("java-formatter").join("config.toml"))
}

type Chain<T> = Arc<Vec<Arc<T>>>;

#[derive(Debug)]
pub struct Resolver {
    options: Options,
    global: Option<ConfigFile>,
    explicit: Option<ConfigFile>,
    projects: Mutex<HashMap<PathBuf, Chain<ConfigFile>, ahash::RandomState>>,
    editors: Mutex<HashMap<PathBuf, Chain<EditorConfig>, ahash::RandomState>>,
}

impl Resolver {
    pub fn new(options: Options) -> Result<Self> {
        let global = if options.no_config {
            None
        } else {
            options
                .global_file
                .as_deref()
                .filter(|path| path.is_file())
                .map(load)
                .transpose()?
        };
        let explicit = options.config_file.as_deref().map(load).transpose()?;

        Ok(Self {
            options,
            global,
            explicit,
            projects: Mutex::default(),
            editors: Mutex::default(),
        })
    }

    pub fn resolve(&self, file: &Path) -> Result<Resolved> {
        let file = std::path::absolute(file).map_err(|source| Error::io(file, source))?;
        let dir = file.parent().unwrap_or(Path::new("/"));
        let mut resolved = Resolved::defaults();

        if !self.options.no_config {
            if let Some(global) = &self.global {
                for layer in global.layers_for(&file) {
                    resolved.apply(layer);
                }
            }

            let mut editor = Layer::new(EDITORCONFIG);

            for config in self.editor_chain(dir).iter() {
                config.values_for(&file, &mut editor.values);
            }

            resolved.apply(&editor);

            for project in self.project_chain(dir)?.iter() {
                for layer in project.layers_for(&file) {
                    resolved.apply(layer);
                }
            }
        }

        if let Some(explicit) = &self.explicit {
            for layer in explicit.layers_for(&file) {
                resolved.apply(layer);
            }
        }

        resolved.apply(&self.options.env);
        resolved.apply(&self.options.cli);
        Ok(resolved)
    }

    pub fn style(&self, file: &Path) -> Result<Style> {
        Ok(Style::from_values(&self.resolve(file)?.values))
    }

    fn project_chain(&self, dir: &Path) -> Result<Chain<ConfigFile>> {
        if let Some(chain) = self.projects.lock().get(dir) {
            return Ok(chain.clone());
        }

        let own = CONFIG_NAMES
            .iter()
            .map(|name| dir.join(name))
            .find(|path| path.is_file())
            .filter(|path| Some(path.as_path()) != self.options.global_file.as_deref())
            .map(|path| load(&path))
            .transpose()?;

        let mut chain = match (&own, dir.parent()) {
            (Some(file), _) if file.root => Vec::new(),
            (_, Some(parent)) => self.project_chain(parent)?.as_ref().clone(),
            (_, None) => Vec::new(),
        };

        chain.extend(own.map(Arc::new));

        let chain = Arc::new(chain);

        self.projects
            .lock()
            .insert(dir.to_path_buf(), chain.clone());
        Ok(chain)
    }

    fn editor_chain(&self, dir: &Path) -> Chain<EditorConfig> {
        if let Some(chain) = self.editors.lock().get(dir) {
            return chain.clone();
        }

        let path = dir.join(EDITORCONFIG);
        let own = fs::read_to_string(&path)
            .ok()
            .map(|text| EditorConfig::parse(&path, &text));

        let mut chain = match (&own, dir.parent()) {
            (Some(config), _) if config.root => Vec::new(),
            (_, Some(parent)) => self.editor_chain(parent).as_ref().clone(),
            (_, None) => Vec::new(),
        };

        chain.extend(own.map(Arc::new));

        let chain = Arc::new(chain);

        self.editors.lock().insert(dir.to_path_buf(), chain.clone());
        chain
    }
}

fn load(path: &Path) -> Result<ConfigFile> {
    let absolute = std::path::absolute(path).map_err(|source| Error::io(path, source))?;
    let text = fs::read_to_string(&absolute).map_err(|source| Error::io(path, source))?;
    ConfigFile::parse(&absolute, &text)
}
