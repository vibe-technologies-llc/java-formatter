use std::mem;

use crate::{
    config::Style,
    maven::xml::{Document, Element, Node},
};

const PROJECT_ORDER: [&str; 29] = [
    "modelVersion",
    "parent",
    "groupId",
    "artifactId",
    "version",
    "packaging",
    "name",
    "description",
    "url",
    "inceptionYear",
    "organization",
    "licenses",
    "developers",
    "contributors",
    "mailingLists",
    "prerequisites",
    "modules",
    "scm",
    "issueManagement",
    "ciManagement",
    "distributionManagement",
    "properties",
    "dependencyManagement",
    "dependencies",
    "repositories",
    "pluginRepositories",
    "build",
    "reporting",
    "profiles",
];

const DEPENDENCY_ORDER: [&str; 9] = [
    "groupId",
    "artifactId",
    "version",
    "type",
    "classifier",
    "scope",
    "systemPath",
    "optional",
    "exclusions",
];

const PLUGIN_ORDER: [&str; 9] = [
    "groupId",
    "artifactId",
    "version",
    "extensions",
    "executions",
    "dependencies",
    "goals",
    "inherited",
    "configuration",
];

const OPAQUE: &str = "configuration";

struct Unit {
    leading: Vec<Node>,
    element: Element,
    trailing: Vec<Node>,
}

struct Split {
    head: Vec<Node>,
    units: Vec<Unit>,
    tail: Vec<Node>,
}

impl Split {
    fn new(children: Vec<Node>) -> Result<Self, Vec<Node>> {
        let structured = children.iter().all(|node| match node {
            Node::Text(_) => node.whitespace().is_some(),
            Node::CData(_) => false,
            _ => true,
        });

        if !structured {
            return Err(children);
        }

        let mut head = Vec::new();
        let mut units: Vec<Unit> = Vec::new();
        let mut pending: Vec<Node> = Vec::new();

        for node in children {
            let on_same_line = pending
                .iter()
                .all(|node| node.whitespace().is_some_and(|text| !text.contains('\n')));

            match node {
                Node::Element(element) => units.push(Unit {
                    leading: mem::take(&mut pending),
                    element,
                    trailing: Vec::new(),
                }),

                Node::Comment(_) if on_same_line => {
                    if let Some(last) = units.last_mut() {
                        last.trailing.append(&mut pending);
                        last.trailing.push(node);
                    } else if head.is_empty() {
                        head.append(&mut pending);
                        head.push(node);
                    } else {
                        pending.push(node);
                    }
                }

                other => pending.push(other),
            }
        }

        Ok(Self {
            head,
            units,
            tail: pending,
        })
    }

    fn join(self) -> Vec<Node> {
        let mut out = self.head;

        for unit in self.units {
            out.extend(unit.leading);
            out.push(Node::Element(unit.element));
            out.extend(unit.trailing);
        }

        out.extend(self.tail);
        out
    }
}

pub fn apply(document: &mut Document, style: &Style) {
    let Some(root) = document.children.iter_mut().find_map(|node| match node {
        Node::Element(element) => Some(element),
        _ => None,
    }) else {
        return;
    };

    if root.name != "project" {
        return;
    }

    if style.maven.canonical_order {
        reorder(root, &PROJECT_ORDER);
    }

    walk(root, style);
}

fn walk(element: &mut Element, style: &Style) {
    let parent = element.name.clone();

    for child in &mut element.children {
        let Node::Element(child) = child else {
            continue;
        };

        if child.name == OPAQUE {
            continue;
        }

        if style.maven.canonical_order {
            match (parent.as_str(), child.name.as_str()) {
                ("dependencies", "dependency") => reorder(child, &DEPENDENCY_ORDER),
                ("plugins", "plugin") => reorder(child, &PLUGIN_ORDER),
                _ => {}
            }
        }

        walk(child, style);
    }

    if style.maven.sort_dependencies && parent == "dependencies" {
        sort_dependencies(element, style.max_blank_lines);
    }
}

fn rank(name: &str, order: &[&str]) -> usize {
    order
        .iter()
        .position(|candidate| *candidate == name)
        .unwrap_or(order.len())
}

fn reorder(element: &mut Element, order: &[&str]) {
    let children = mem::take(&mut element.children);

    element.children = match Split::new(children) {
        Ok(mut split) => {
            split
                .units
                .sort_by_key(|unit| rank(&unit.element.name, order));
            split.join()
        }

        Err(children) => children,
    };
}

fn shows_blank_line(unit: &Unit, max_blank_lines: usize) -> bool {
    max_blank_lines > 0
        && unit
            .leading
            .iter()
            .filter_map(Node::whitespace)
            .any(|text| text.matches('\n').count() > 1)
}

fn coordinates(unit: &Unit) -> (String, String) {
    let field = |name: &str| {
        unit.element
            .child(name)
            .map_or_else(String::new, Element::text)
    };
    (field("groupId"), field("artifactId"))
}

fn sort_dependencies(element: &mut Element, max_blank_lines: usize) {
    let children = mem::take(&mut element.children);
    let mut split = match Split::new(children) {
        Ok(split) => split,

        Err(children) => {
            element.children = children;
            return;
        }
    };

    let mut runs: Vec<Vec<Unit>> = Vec::new();

    for unit in mem::take(&mut split.units) {
        let starts_run = runs.is_empty() || shows_blank_line(&unit, max_blank_lines);
        if starts_run {
            runs.push(vec![unit]);
        } else if let Some(run) = runs.last_mut() {
            run.push(unit);
        }
    }

    for mut run in runs {
        let header = mem::take(&mut run[0].leading);

        run.sort_by_cached_key(coordinates);

        let own = mem::take(&mut run[0].leading);

        run[0].leading = concatenate_trivia(header, own);
        split.units.extend(run);
    }

    element.children = split.join();
}

fn concatenate_trivia(mut first: Vec<Node>, second: Vec<Node>) -> Vec<Node> {
    for node in second {
        if let (Some(Node::Text(previous)), Node::Text(next)) = (first.last_mut(), &node) {
            let newlines = previous
                .matches('\n')
                .count()
                .max(next.matches('\n').count());
            let indent = next.rsplit('\n').next().unwrap_or(next);

            *previous = format!("{}{indent}", "\n".repeat(newlines));
            continue;
        }

        first.push(node);
    }
    first
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::maven::{format, xml};

    fn ordered(source: &str, canonical: bool, sort: bool) -> String {
        let mut style = Style::default();

        style.maven.canonical_order = canonical;
        style.maven.sort_dependencies = sort;

        let mut document = xml::parse(source, Path::new("pom.xml")).unwrap();

        apply(&mut document, &style);
        format::print(&document, source, &style)
    }

    #[test]
    fn project_children_follow_the_canonical_order_with_their_comments() {
        let source = "<project> <!-- head -->\n  <dependencies/>\n\n  <!-- coordinates -->\n  <artifactId>a</artifactId> <!-- why -->\n  <custom/>\n  <modelVersion>4.0.0</modelVersion>\n  <groupId>g</groupId>\n  <!-- dangling -->\n</project>";

        let formatted = ordered(source, true, false);

        assert_eq!(
            formatted,
            "<project> <!-- head -->\n    <modelVersion>4.0.0</modelVersion>\n    <groupId>g</groupId>\n\n    <!-- coordinates -->\n    <artifactId>a</artifactId> <!-- why -->\n    <dependencies/>\n    <custom/>\n    <!-- dangling -->\n</project>\n"
        );
    }

    #[test]
    fn dependency_and_plugin_children_are_ordered() {
        let source = "<project><dependencies><dependency><scope>test</scope><artifactId>a</artifactId><groupId>g</groupId></dependency></dependencies><build><plugins><plugin><configuration><z/><a/></configuration><artifactId>p</artifactId></plugin></plugins></build></project>";

        let formatted = ordered(source, true, false);

        assert_eq!(
            formatted,
            "<project>\n    <dependencies>\n        <dependency>\n            <groupId>g</groupId>\n            <artifactId>a</artifactId>\n            <scope>test</scope>\n        </dependency>\n    </dependencies>\n    <build>\n        <plugins>\n            <plugin>\n                <artifactId>p</artifactId>\n                <configuration>\n                    <z/>\n                    <a/>\n                </configuration>\n            </plugin>\n        </plugins>\n    </build>\n</project>\n"
        );
    }

    #[test]
    fn other_roots_are_not_reordered() {
        let source = "<settings><version/><modelVersion/></settings>";

        let formatted = ordered(source, true, true);

        assert_eq!(
            formatted,
            "<settings>\n    <version/>\n    <modelVersion/>\n</settings>\n"
        );
    }

    #[test]
    fn dependencies_sort_within_blank_line_runs() {
        let dependency = |group: &str, artifact: &str| {
            format!(
                "<dependency><groupId>{group}</groupId><artifactId>{artifact}</artifactId></dependency>"
            )
        };
        let source = format!(
            "<project><dependencies>\n<!-- web -->\n{}\n{}\n<!-- needs b -->\n{}\n\n<!-- test -->\n{}\n{}\n</dependencies></project>",
            dependency("org.z", "z"),
            dependency("org.b", "b"),
            dependency("org.a", "a"),
            dependency("junit", "junit"),
            dependency("io.mockk", "mockk"),
        );

        let formatted = ordered(&source, false, true);

        let line = |group: &str, artifact: &str| {
            format!(
                "        <dependency>\n            <groupId>{group}</groupId>\n            <artifactId>{artifact}</artifactId>\n        </dependency>\n"
            )
        };
        let expected = format!(
            "<project>\n    <dependencies>\n        <!-- web -->\n        <!-- needs b -->\n{}{}{}\n        <!-- test -->\n{}{}    </dependencies>\n</project>\n",
            line("org.a", "a"),
            line("org.b", "b"),
            line("org.z", "z"),
            line("io.mockk", "mockk"),
            line("junit", "junit"),
        );

        assert_eq!(formatted, expected);
    }

    #[test]
    fn sorting_and_ordering_are_idempotent() {
        let source = "<project>\n<dependencies>\n<!-- a -->\n<dependency><artifactId>z</artifactId><groupId>b</groupId></dependency>\n<dependency><groupId>a</groupId></dependency><!-- t -->\n</dependencies>\n<modelVersion>4</modelVersion>\n</project>";

        let once = ordered(source, true, true);

        assert_eq!(ordered(&once, true, true), once);
    }
}
