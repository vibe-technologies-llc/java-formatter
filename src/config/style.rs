use std::collections::BTreeMap;

use super::{
    layers::{Layer, Resolved},
    schema::{SETTINGS, Value},
};
use crate::error::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Auto,
    Lf,
    Crlf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorPosition {
    End,
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationOrder {
    Source,
    Length,
    Alphabetical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailingCommas {
    Preserve,
    Add,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentWrapping {
    Chop,
    Fill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyBody {
    Split,
    Join,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnbracedBody {
    SameLine,
    NextLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalAnnotations {
    Preserve,
    Inline,
    ByArguments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WildcardImports {
    Preserve,
    Expand,
    Collapse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaStyle {
    pub blank_lines_between_members: usize,
    pub blank_lines_after_class_header: usize,
    pub blank_lines_after_anonymous_class_header: usize,
    pub blank_lines_before_class_end: usize,
    pub keep_class_header_gap: bool,
    pub binary_operator_position: OperatorPosition,
    pub keep_bodyless_method_gaps: bool,
    pub empty_body: EmptyBody,
    pub unbraced_body: UnbracedBody,
    pub align_parameters: bool,
    pub keep_chain_breaks: bool,
    pub space_before_array_initializer: bool,
    pub space_empty_for_clauses: bool,
    pub local_annotations: LocalAnnotations,
    pub paragraphs: bool,
    pub javadoc_reflow: bool,
    pub javadoc_align_tags: bool,
    pub javadoc_split_inline_tags: bool,
    pub final_locals: bool,
    pub final_parameters: bool,
    pub final_catch_parameters: bool,
    pub sort_modifiers: bool,
    pub remove_redundant_modifiers: bool,
    pub sort_annotations: AnnotationOrder,
    pub sort_annotation_elements: bool,
    pub annotation_elements: BTreeMap<String, Vec<String>>,
    pub dependency_annotations: bool,
    pub sort_imports: bool,
    pub import_layout: Vec<String>,
    pub remove_unused_imports: bool,
    pub wildcard_imports: WildcardImports,
    pub wildcard_threshold: usize,
    pub add_braces: bool,
    pub uppercase_long_suffix: bool,
    pub indent_switch_cases: bool,
    pub trailing_commas: TrailingCommas,
    pub argument_wrapping: ArgumentWrapping,
}

impl JavaStyle {
    #[must_use]
    pub fn adds_final(&self) -> bool {
        self.final_locals || self.final_parameters || self.final_catch_parameters
    }

    #[must_use]
    pub fn changes_class_files(&self) -> bool {
        self.adds_final()
            || self.remove_redundant_modifiers
            || self.sort_annotations != AnnotationOrder::Source
            || self.sort_annotation_elements
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradleStyle {
    pub sort_dependencies: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MavenStyle {
    pub canonical_order: bool,
    pub sort_dependencies: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub indent_width: usize,
    pub continuation_width: usize,
    pub use_tabs: bool,
    pub max_width: usize,
    pub line_ending: LineEnding,
    pub max_blank_lines: usize,
    pub java: JavaStyle,
    pub gradle: GradleStyle,
    pub maven: MavenStyle,
}

impl Default for Style {
    fn default() -> Self {
        let values: BTreeMap<&'static str, Value> = SETTINGS
            .iter()
            .map(|setting| (setting.key, (setting.default)()))
            .collect();
        Self::from_values(&values)
    }
}

impl Style {
    pub fn with_settings<'a>(
        origin: &str,
        settings: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self> {
        let mut layer = Layer::new(origin);

        for (key, value) in settings {
            layer.set(key, value)?;
        }

        let mut resolved = Resolved::defaults();

        resolved.apply(&layer);
        Ok(Self::from_values(&resolved.values))
    }

    pub fn from_values(values: &BTreeMap<&'static str, Value>) -> Self {
        let read = Reader(values);

        Self {
            indent_width: read.size("indent-width"),
            continuation_width: read.size("continuation-width"),
            use_tabs: read.flag("use-tabs"),
            max_width: read.size("max-width"),
            line_ending: match read.choice("line-ending") {
                "lf" => LineEnding::Lf,
                "crlf" => LineEnding::Crlf,
                _ => LineEnding::Auto,
            },
            max_blank_lines: read.size("max-blank-lines"),
            java: JavaStyle {
                blank_lines_between_members: read.size("java.blank-lines-between-members"),
                blank_lines_after_class_header: read.size("java.blank-lines-after-class-header"),
                blank_lines_after_anonymous_class_header: read
                    .size("java.blank-lines-after-anonymous-class-header"),
                blank_lines_before_class_end: read.size("java.blank-lines-before-class-end"),
                keep_class_header_gap: read.flag("java.keep-class-header-gap"),
                binary_operator_position: match read.choice("java.binary-operator-position") {
                    "start" => OperatorPosition::Start,
                    _ => OperatorPosition::End,
                },
                keep_bodyless_method_gaps: read.flag("java.keep-bodyless-method-gaps"),
                empty_body: match read.choice("java.empty-body") {
                    "join" => EmptyBody::Join,
                    _ => EmptyBody::Split,
                },
                unbraced_body: match read.choice("java.unbraced-body") {
                    "next-line" => UnbracedBody::NextLine,
                    _ => UnbracedBody::SameLine,
                },
                align_parameters: read.flag("java.align-parameters"),
                keep_chain_breaks: read.flag("java.keep-chain-breaks"),
                space_before_array_initializer: read.flag("java.space-before-array-initializer"),
                space_empty_for_clauses: read.flag("java.space-empty-for-clauses"),
                local_annotations: match read.choice("java.local-annotations") {
                    "inline" => LocalAnnotations::Inline,
                    "by-arguments" => LocalAnnotations::ByArguments,
                    _ => LocalAnnotations::Preserve,
                },
                paragraphs: read.flag("java.paragraphs"),
                javadoc_reflow: read.flag("java.javadoc-reflow"),
                javadoc_align_tags: read.flag("java.javadoc-align-tags"),
                javadoc_split_inline_tags: read.flag("java.javadoc-split-inline-tags"),
                final_locals: read.flag("java.final-locals"),
                final_parameters: read.flag("java.final-parameters"),
                final_catch_parameters: read.flag("java.final-catch-parameters"),
                sort_modifiers: read.flag("java.sort-modifiers"),
                remove_redundant_modifiers: read.flag("java.remove-redundant-modifiers"),
                sort_annotations: match read.choice("java.sort-annotations") {
                    "length" => AnnotationOrder::Length,
                    "alphabetical" => AnnotationOrder::Alphabetical,
                    _ => AnnotationOrder::Source,
                },
                sort_annotation_elements: read.flag("java.sort-annotation-elements"),
                annotation_elements: read.table("java.annotation-elements"),
                dependency_annotations: read.flag("java.dependency-annotations"),
                sort_imports: read.flag("java.sort-imports"),
                import_layout: read.list("java.import-layout"),
                remove_unused_imports: read.flag("java.remove-unused-imports"),
                wildcard_imports: match read.choice("java.wildcard-imports") {
                    "expand" => WildcardImports::Expand,
                    "collapse" => WildcardImports::Collapse,
                    _ => WildcardImports::Preserve,
                },
                wildcard_threshold: read.size("java.wildcard-threshold"),
                add_braces: read.flag("java.add-braces"),
                uppercase_long_suffix: read.flag("java.uppercase-long-suffix"),
                indent_switch_cases: read.flag("java.indent-switch-cases"),
                trailing_commas: match read.choice("java.trailing-commas") {
                    "add" => TrailingCommas::Add,
                    "remove" => TrailingCommas::Remove,
                    _ => TrailingCommas::Preserve,
                },
                argument_wrapping: match read.choice("java.argument-wrapping") {
                    "fill" => ArgumentWrapping::Fill,
                    _ => ArgumentWrapping::Chop,
                },
            },
            gradle: GradleStyle {
                sort_dependencies: read.flag("gradle.sort-dependencies"),
            },
            maven: MavenStyle {
                canonical_order: read.flag("maven.canonical-order"),
                sort_dependencies: read.flag("maven.sort-dependencies"),
            },
        }
    }

    pub fn indent_unit(&self) -> String {
        if self.use_tabs {
            "\t".to_owned()
        } else {
            " ".repeat(self.indent_width)
        }
    }
}

struct Reader<'a>(&'a BTreeMap<&'static str, Value>);

impl Reader<'_> {
    fn value(&self, key: &str) -> &Value {
        self.0
            .get(key)
            .unwrap_or_else(|| panic!("the resolved settings always carry `{key}`"))
    }

    fn flag(&self, key: &str) -> bool {
        matches!(self.value(key), Value::Bool(true))
    }

    fn size(&self, key: &str) -> usize {
        match self.value(key) {
            Value::Int(value) => usize::try_from(*value).unwrap_or(0),
            _ => 0,
        }
    }

    fn choice(&self, key: &str) -> &'static str {
        match self.value(key) {
            Value::Choice(value) => value,
            _ => "",
        }
    }

    fn list(&self, key: &str) -> Vec<String> {
        match self.value(key) {
            Value::List(items) => items.clone(),
            _ => Vec::new(),
        }
    }

    fn table(&self, key: &str) -> BTreeMap<String, Vec<String>> {
        match self.value(key) {
            Value::Table(entries) => entries.clone(),
            _ => BTreeMap::new(),
        }
    }
}
