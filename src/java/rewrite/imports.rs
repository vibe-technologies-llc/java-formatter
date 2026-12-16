use std::collections::{HashMap, HashSet};

use super::{
    off_regions,
    wildcards::{self, Candidate, Import, Request, Scope},
};
use crate::{
    config::{JavaStyle, WildcardImports},
    java::{
        lexer::{Lexed, TokenKind, Trivia, TriviaKind},
        packages::Packages,
        syntax::{Node, NodeKind},
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportLine {
    Source(usize),
    Added(String),
}

#[derive(Debug, Default)]
pub struct ImportPlan {
    pub sections: Vec<Vec<ImportLine>>,
    pub in_place: bool,
}

#[derive(Clone, Debug)]
struct Entry {
    line: ImportLine,
    name: String,
    is_static: bool,
    is_module: bool,
    wildcard: bool,
    commented: bool,
    blank_before: bool,
}

#[derive(Debug)]
struct Slot {
    is_static: bool,
    prefix: String,
}

impl ImportPlan {
    pub fn build(
        lexed: &Lexed<'_>,
        tree: &Node,
        java: &JavaStyle,
        packages: Option<&Packages>,
    ) -> Self {
        let imports: Vec<&Node> = tree.children_of(NodeKind::ImportDecl).collect();

        if imports.is_empty() {
            return Self::default();
        }

        let entries: Vec<Entry> = imports.iter().map(|node| entry(lexed, node)).collect();

        if !in_header_position(tree) || touches_off_region(lexed, &imports) {
            let all: Vec<&Entry> = entries.iter().collect();

            return Self {
                sections: source_sections(&all),
                in_place: true,
            };
        }

        let used = if java.remove_unused_imports {
            Some(used_identifiers(lexed, tree, &imports))
        } else {
            None
        };

        let mut seen = HashSet::new();

        let kept: Vec<&Entry> = entries
            .iter()
            .filter(|entry| {
                let key = (
                    entry.is_static,
                    entry.is_module,
                    entry.name.clone(),
                    entry.wildcard,
                );
                let first = seen.insert(key);

                if !first && !entry.commented {
                    return false;
                }

                let Some(used) = &used else {
                    return true;
                };

                if entry.wildcard || entry.is_module || entry.commented {
                    return true;
                }

                let simple = entry.name.rsplit('.').next().unwrap_or(&entry.name);
                used.contains(simple)
            })
            .collect();
        let rewritten = match packages {
            Some(packages) if java.wildcard_imports != WildcardImports::Preserve => {
                rewrite_wildcards(lexed, tree, &kept, java, packages)
            }

            _ => kept.into_iter().cloned().collect(),
        };
        let kept: Vec<&Entry> = rewritten.iter().collect();

        let sections = if java.sort_imports {
            sorted_sections(&kept, &java.import_layout)
        } else {
            source_sections(&kept)
        };
        Self {
            sections,
            in_place: false,
        }
    }
}

fn rewrite_wildcards(
    lexed: &Lexed<'_>,
    tree: &Node,
    kept: &[&Entry],
    java: &JavaStyle,
    packages: &Packages,
) -> Vec<Entry> {
    let scope = Scope::new(lexed, tree, packages);
    let candidates: Vec<Candidate> = kept
        .iter()
        .map(|entry| Candidate {
            import: Import {
                is_static: entry.is_static,
                is_module: entry.is_module,
                name: entry.name.clone(),
            },
            commented: entry.commented,
        })
        .collect();
    let used = wildcards::used_names(lexed, tree);
    let declared_anywhere = wildcards::declared_anywhere(lexed, tree);

    let request = Request {
        mode: java.wildcard_imports,
        threshold: java.wildcard_threshold,
        used: &used,
        declared_anywhere: &declared_anywhere,
    };
    let planned = wildcards::plan(&scope, &candidates, &request);

    let mut out = Vec::new();

    for ((entry, candidate), replacement) in kept.iter().zip(&candidates).zip(planned) {
        if replacement.len() == 1 && replacement[0] == candidate.import {
            out.push((*entry).clone());
            continue;
        }

        for (position, import) in replacement.into_iter().enumerate() {
            out.push(Entry {
                line: ImportLine::Added(import.name.clone()),
                wildcard: import.name.ends_with(".*"),
                name: import.name,
                is_static: false,
                is_module: false,
                commented: false,
                blank_before: position == 0 && entry.blank_before,
            });
        }
    }
    out
}

fn in_header_position(tree: &Node) -> bool {
    let kinds: Vec<NodeKind> = tree.nodes().map(|node| node.kind).collect();
    let first = kinds.iter().position(|kind| *kind == NodeKind::ImportDecl);
    let last = kinds.iter().rposition(|kind| *kind == NodeKind::ImportDecl);

    match (first, last) {
        (Some(first), Some(last)) => {
            kinds[..first]
                .iter()
                .all(|kind| *kind == NodeKind::PackageDecl)
                && kinds[first..=last]
                    .iter()
                    .all(|kind| *kind == NodeKind::ImportDecl)
        }

        _ => true,
    }
}

fn entry(lexed: &Lexed<'_>, node: &Node) -> Entry {
    let tokens = node.tokens();
    let texts: Vec<&str> = tokens.iter().map(|token| lexed.text(*token)).collect();
    let is_static = texts.get(1) == Some(&"static");
    let is_module = texts.get(1) == Some(&"module") && texts.len() > 3;

    let skip = 1 + usize::from(is_static || is_module);
    let body: Vec<&str> = texts[skip..texts.len().saturating_sub(1)].to_vec();
    let wildcard = body.last() == Some(&"*");
    let name = body.concat();

    let first_token = tokens[0];
    let last_token = tokens[tokens.len() - 1];
    let has_comment = |index: usize| {
        lexed
            .leading_trivia(index)
            .iter()
            .any(|trivia| trivia.kind != TriviaKind::Whitespace)
    };
    let inner_comments = tokens[1..].iter().any(|token| has_comment(*token));

    let leading_comments = comment_directly_above(lexed, first_token);
    let trailing_comments = has_trailing_comment(lexed, last_token);

    let blank_before = lexed
        .leading_trivia(first_token)
        .iter()
        .filter(|trivia| trivia.kind == TriviaKind::Whitespace)
        .any(|trivia| lexed.trivia_text(trivia).matches('\n').count() > 1);

    Entry {
        line: ImportLine::Source(first_token),
        name,
        is_static,
        is_module,
        wildcard,
        commented: inner_comments || leading_comments || trailing_comments,
        blank_before,
    }
}

fn has_trailing_comment(lexed: &Lexed<'_>, token: usize) -> bool {
    trailing_comments_end(lexed, token).is_some()
}

fn trailing_comments_end(lexed: &Lexed<'_>, token: usize) -> Option<u32> {
    let next = token + 1;

    if next >= lexed.tokens.len() {
        return None;
    }

    let mut pending_block = None;

    for trivia in lexed.leading_trivia(next) {
        match trivia.kind {
            TriviaKind::LineComment => return Some(trivia.end),
            TriviaKind::BlockComment => pending_block = Some(trivia.end),

            TriviaKind::Whitespace if lexed.trivia_text(trivia).contains('\n') => {
                return pending_block;
            }

            TriviaKind::Whitespace => {}
        }
    }
    pending_block.filter(|_| next == lexed.eof())
}

fn touches_off_region(lexed: &Lexed<'_>, imports: &[&Node]) -> bool {
    let regions = off_regions(lexed);
    let (Some(first), Some(last)) = (
        imports.first().and_then(|node| node.first_token()),
        imports.last().and_then(|node| node.last_token()),
    ) else {
        return false;
    };
    let start = lexed
        .leading_trivia(first)
        .first()
        .map_or(lexed.tokens[first].start, |trivia| trivia.start);
    let end = trailing_comments_end(lexed, last).unwrap_or(lexed.tokens[last].end);

    regions
        .iter()
        .any(|&(region_start, region_end)| region_start < end && region_end > start)
}

fn comment_directly_above(lexed: &Lexed<'_>, token: usize) -> bool {
    let trivia = lexed.leading_trivia(token);
    let has_newline = |item: &Trivia| {
        item.kind == TriviaKind::Whitespace && lexed.trivia_text(item).contains('\n')
    };

    let own_lines = match trivia.iter().position(has_newline) {
        Some(first_newline) if token > 0 => &trivia[first_newline..],
        _ => trivia,
    };
    let Some(last_comment) = own_lines
        .iter()
        .rposition(|item| item.kind != TriviaKind::Whitespace)
    else {
        return false;
    };

    let newlines: usize = own_lines[last_comment + 1..]
        .iter()
        .map(|item| lexed.trivia_text(item).matches('\n').count())
        .sum();
    newlines <= 1
}

fn used_identifiers(lexed: &Lexed<'_>, tree: &Node, imports: &[&Node]) -> HashSet<String> {
    let excluded: HashSet<usize> = imports
        .iter()
        .flat_map(|node| node.tokens())
        .chain(
            tree.children_of(NodeKind::PackageDecl)
                .flat_map(Node::direct_tokens),
        )
        .collect();

    let mut used: HashSet<String> = (0..lexed.tokens.len())
        .filter(|index| lexed.kind(*index) == TokenKind::Ident && !excluded.contains(index))
        .map(|index| lexed.text(index).to_owned())
        .collect();

    for trivia in &lexed.trivia {
        let text = lexed.trivia_text(trivia);

        if trivia.kind == TriviaKind::BlockComment && text.starts_with("/**")
            || trivia.kind == TriviaKind::LineComment && text.starts_with("///")
        {
            used.extend(words(text));
        }
    }
    used
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
}

fn parse_layout(layout: &[String]) -> Vec<Vec<Slot>> {
    let mut sections = vec![Vec::new()];

    for pattern in layout {
        let pattern = pattern.trim();

        if pattern.is_empty() {
            sections.push(Vec::new());
            continue;
        }

        let (is_static, rest) = match pattern.strip_prefix("static") {
            Some(rest) if rest.starts_with(char::is_whitespace) => (true, rest.trim()),
            _ => (false, pattern),
        };
        let prefix = rest.strip_suffix('*').unwrap_or(rest).to_owned();

        if let Some(section) = sections.last_mut() {
            section.push(Slot { is_static, prefix });
        }
    }

    sections.retain(|section| !section.is_empty());
    sections
}

fn sorted_sections(kept: &[&Entry], layout: &[String]) -> Vec<Vec<ImportLine>> {
    let layout = parse_layout(layout);
    let slots: Vec<(usize, &Slot)> = layout
        .iter()
        .enumerate()
        .flat_map(|(section, slots)| slots.iter().map(move |slot| (section, slot)))
        .collect();

    let mut buckets: HashMap<(usize, usize), Vec<&Entry>> = HashMap::new();
    let mut modules = Vec::new();

    for entry in kept {
        if entry.is_module {
            modules.push(*entry);
            continue;
        }

        let best = |strict: bool| {
            slots
                .iter()
                .enumerate()
                .filter(|(_, (_, slot))| {
                    (!strict || slot.is_static == entry.is_static)
                        && entry.name.starts_with(&slot.prefix)
                })
                .max_by_key(|(index, (_, slot))| (slot.prefix.len(), usize::MAX - index))
                .map(|(index, (section, _))| (*section, index))
        };
        let key = best(true)
            .or_else(|| best(false))
            .unwrap_or((layout.len(), 0));

        buckets.entry(key).or_default().push(*entry);
    }

    let mut sections = Vec::new();

    if !modules.is_empty() {
        modules.sort_by(|left, right| left.name.cmp(&right.name));
        sections.push(modules.iter().map(|entry| entry.line.clone()).collect());
    }

    for section in 0..=layout.len() {
        let mut tokens = Vec::new();

        for index in 0..slots.len().max(1) {
            if let Some(entries) = buckets.get_mut(&(section, index)) {
                entries.sort_by(|left, right| left.name.cmp(&right.name));
                tokens.extend(entries.iter().map(|entry| entry.line.clone()));
            }
        }

        if !tokens.is_empty() {
            sections.push(tokens);
        }
    }
    sections
}

fn source_sections(kept: &[&Entry]) -> Vec<Vec<ImportLine>> {
    let mut sections: Vec<Vec<ImportLine>> = Vec::new();

    for entry in kept {
        match sections.last_mut() {
            Some(section) if !entry.blank_before => section.push(entry.line.clone()),
            _ => sections.push(vec![entry.line.clone()]),
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Style,
        java::{lexer::lex, parser::parse},
    };

    fn plan(source: &str, java: &JavaStyle) -> Vec<Vec<String>> {
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();

        let plan = ImportPlan::build(&lexed, &tree, java, None);
        plan.sections
            .iter()
            .map(|section| {
                section
                    .iter()
                    .map(|line| {
                        let ImportLine::Source(token) = line else {
                            return format!("added {line:?}");
                        };
                        let mut index = *token;
                        let mut text = String::new();

                        while lexed.text(index) != ";" {
                            text.push_str(lexed.text(index));
                            text.push(' ');
                            index += 1;
                        }
                        text.trim_end().to_owned()
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn imports_sort_into_layout_sections() {
        let java = Style::default().java;
        let sections = plan(
            "import java.util.List;\nimport static org.junit.Assert.assertEquals;\nimport com.acme.Widget;\nimport javax.inject.Inject;\nimport java.io.File;\nclass A { List<File> a; Widget w; @Inject int x; { assertEquals(1, 1); } }",
            &java,
        );

        assert_eq!(
            sections,
            vec![
                vec!["import com . acme . Widget"],
                vec![
                    "import javax . inject . Inject",
                    "import java . io . File",
                    "import java . util . List"
                ],
                vec!["import static org . junit . Assert . assertEquals"],
            ]
        );
    }

    #[test]
    fn unused_and_duplicate_imports_are_removed() {
        let java = Style::default().java;
        let sections = plan(
            "import a.Used;\nimport a.Unused;\nimport a.Used;\nimport b.*;\n/** {@link a.Doc} */\nimport a.Doc;\nclass A { Used u; }",
            &java,
        );

        assert_eq!(
            sections,
            vec![vec!["import a . Doc", "import a . Used", "import b . *"]]
        );
    }

    #[test]
    fn a_comment_keeps_an_import_wherever_it_sorts() {
        let java = Style::default().java;
        let sections = plan(
            "package p;\n\n// first\nimport b.First;\nimport a.Gone;\nclass A {}",
            &java,
        );

        assert_eq!(sections, vec![vec!["import b . First"]]);
    }

    #[test]
    fn only_a_comment_directly_above_keeps_an_import() {
        let java = Style::default().java;
        let sections = plan(
            "package p;\n\n// header\n\nimport c.Gone;\n// why\nimport b.Kept;\nimport a.Also; // trailing\nimport a.Next;\nclass A {}",
            &java,
        );

        assert_eq!(sections, vec![vec!["import a . Also", "import b . Kept"]]);
    }

    #[test]
    fn imports_touching_a_formatter_off_region_are_left_in_place() {
        let java = Style::default().java;
        let sections = plan(
            "// @formatter:off\nimport z.Gone;\n// @formatter:on\nimport a.B;\nclass X {}",
            &java,
        );

        assert_eq!(sections, vec![vec!["import z . Gone", "import a . B"]]);
    }

    #[test]
    fn a_marker_running_into_the_next_declaration_does_not_leave_imports_in_place() {
        let java = Style::default().java;
        let sections = plan("import a.Gone;/* java-formatter:off */ class A {}", &java);

        assert_eq!(sections, Vec::<Vec<String>>::new());
    }

    #[test]
    fn imports_after_a_member_are_left_in_place() {
        let java = Style::default().java;
        let sections = plan("{}\nimport z.Gone;\n", &java);

        assert_eq!(sections, vec![vec!["import z . Gone"]]);
    }

    #[test]
    fn scattered_imports_are_left_in_place() {
        let java = Style::default().java;
        let sections = plan("import z.Gone;\nclass X {}\nimport a.B;\n", &java);

        assert_eq!(sections, vec![vec!["import z . Gone", "import a . B"]]);
    }

    #[test]
    fn commented_imports_are_kept() {
        let java = Style::default().java;
        let sections = plan("import a.Unused; // keep\nclass A {}", &java);

        assert_eq!(sections, vec![vec!["import a . Unused"]]);
    }

    #[test]
    fn a_block_comment_that_runs_into_the_next_token_does_not_keep_an_import() {
        let java = Style::default().java;
        let kept = plan(
            "import a.Unused; /* keep */
class A {}",
            &java,
        );
        let dropped = plan("import a.Unused; /* class */ class A {}", &java);

        assert_eq!(kept, vec![vec!["import a . Unused"]]);
        assert_eq!(dropped, Vec::<Vec<String>>::new());
    }

    #[test]
    fn package_annotations_keep_their_imports() {
        let java = Style::default().java;
        let sections = plan(
            "@NullMarked\npackage a.b;\n\nimport org.jspecify.annotations.NullMarked;\n",
            &java,
        );

        assert_eq!(
            sections,
            vec![vec!["import org . jspecify . annotations . NullMarked"]]
        );
    }
}
