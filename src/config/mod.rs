#[cfg(feature = "cli")]
mod editorconfig;
pub mod import;
pub mod layers;
pub mod presets;
#[cfg(feature = "cli")]
mod resolver;
pub mod schema;
mod style;

#[cfg(feature = "cli")]
pub use self::resolver::{CONFIG_NAMES, EDITORCONFIG, Options, Resolver, global_config_path};
pub use self::{
    layers::{ConfigFile, Layer, Resolved},
    presets::Preset,
    style::{
        AnnotationOrder, ArgumentWrapping, EmptyBody, GradleStyle, JavaStyle, LineEnding,
        LocalAnnotations, MavenStyle, OperatorPosition, Style, TrailingCommas, UnbracedBody,
        WildcardImports,
    },
};
