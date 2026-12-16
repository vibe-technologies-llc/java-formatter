use std::collections::HashSet;

use crate::{
    config::JavaStyle,
    java::{
        lexer::Lexed,
        syntax::{Node, NodeKind, is_type_decl},
    },
};

const INTERFACE_FIELD: [&str; 3] = ["public", "static", "final"];
const INTERFACE_MEMBER_TYPE: [&str; 2] = ["public", "static"];
const OWN_BODY_KINDS: [&str; 3] = ["default", "static", "private"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Interface,
    Class {
        final_methods: bool,
        enumeration: bool,
    },
}

pub fn plan(lexed: &Lexed<'_>, tree: &Node, java: &JavaStyle) -> HashSet<usize> {
    if !java.remove_redundant_modifiers {
        return HashSet::new();
    }
    redundant(lexed, tree)
}

pub fn redundant(lexed: &Lexed<'_>, tree: &Node) -> HashSet<usize> {
    let mut found = HashSet::new();
    let finder = Finder { lexed };

    tree.walk(&mut |node| {
        if matches!(
            node.kind,
            NodeKind::InterfaceDecl | NodeKind::AnnotationDecl
        ) {
            finder.mark(node, &mut found, |text| text == "abstract");
        }

        if let Some((owner, body)) = finder.owner(node) {
            for member in body.nodes() {
                finder.member(owner, member, &mut found);
            }
        }
    });
    found
}

struct Finder<'a> {
    lexed: &'a Lexed<'a>,
}

impl Finder<'_> {
    fn owner<'n>(&self, node: &'n Node) -> Option<(Owner, &'n Node)> {
        let class = |final_methods| Owner::Class {
            final_methods,
            enumeration: false,
        };

        match node.kind {
            NodeKind::InterfaceDecl | NodeKind::AnnotationDecl => {
                Some((Owner::Interface, node.child(NodeKind::ClassBody)?))
            }

            NodeKind::ClassDecl => Some((
                class(self.has(node, "final")),
                node.child(NodeKind::ClassBody)?,
            )),
            NodeKind::RecordDecl => Some((class(true), node.child(NodeKind::ClassBody)?)),

            NodeKind::EnumDecl => {
                let body = node.child(NodeKind::EnumBody)?;
                let constant_bodies = body
                    .children_of(NodeKind::EnumConstant)
                    .any(|constant| constant.child(NodeKind::ClassBody).is_some());

                Some((
                    Owner::Class {
                        final_methods: !constant_bodies,
                        enumeration: true,
                    },
                    body,
                ))
            }

            NodeKind::NewObject | NodeKind::EnumConstant => {
                Some((class(false), node.child(NodeKind::ClassBody)?))
            }

            _ => None,
        }
    }

    fn member(&self, owner: Owner, member: &Node, found: &mut HashSet<usize>) {
        match owner {
            Owner::Interface => match member.kind {
                NodeKind::FieldDecl => {
                    self.mark(member, found, |text| INTERFACE_FIELD.contains(&text));
                }

                NodeKind::MethodDecl => {
                    let private = self.has(member, "private");
                    let bodiless = member.child(NodeKind::Block).is_none()
                        && !OWN_BODY_KINDS.iter().any(|kind| self.has(member, kind));

                    self.mark(member, found, |text| {
                        (text == "public" && !private) || (text == "abstract" && bodiless)
                    });
                }

                kind if is_type_decl(kind) => {
                    self.mark(member, found, |text| INTERFACE_MEMBER_TYPE.contains(&text));
                }

                _ => {}
            },
            Owner::Class {
                final_methods,
                enumeration,
            } => match member.kind {
                NodeKind::InterfaceDecl
                | NodeKind::EnumDecl
                | NodeKind::RecordDecl
                | NodeKind::AnnotationDecl => {
                    self.mark(member, found, |text| text == "static");
                }

                NodeKind::MethodDecl if final_methods => {
                    self.mark(member, found, |text| text == "final");
                }

                NodeKind::ConstructorDecl if enumeration => {
                    self.mark(member, found, |text| text == "private");
                }

                _ => {}
            },
        }
    }

    fn mark(&self, decl: &Node, found: &mut HashSet<usize>, redundant: impl Fn(&str) -> bool) {
        if let Some(modifiers) = decl.child(NodeKind::Modifiers) {
            found.extend(
                modifiers
                    .direct_tokens()
                    .filter(|token| redundant(self.lexed.text(*token))),
            );
        }
    }

    fn has(&self, decl: &Node, keyword: &str) -> bool {
        decl.child(NodeKind::Modifiers).is_some_and(|modifiers| {
            modifiers
                .direct_tokens()
                .any(|token| self.lexed.text(token) == keyword)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::{lexer::lex, parser::parse};

    fn removed(source: &str) -> Vec<String> {
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();

        let mut tokens: Vec<usize> = redundant(&lexed, &tree).into_iter().collect();

        tokens.sort_unstable();
        tokens
            .into_iter()
            .map(|token| lexed.text(token).to_owned())
            .collect()
    }

    #[test]
    fn interface_members_lose_what_the_interface_implies() {
        let source = "interface I {
            public static final int X = 1;
            public abstract void a();
            public default void b() {}
            public static void c() {}
            private void d() {}
            private static void e() {}
            public static class C {}
            public static abstract interface J {}
        }";

        assert_eq!(
            removed(source),
            [
                "public", "static", "final", "public", "abstract", "public", "public", "public",
                "static", "public", "static", "abstract",
            ]
        );
    }

    #[test]
    fn annotation_interfaces_imply_the_same_as_interfaces() {
        let source = "abstract @interface A {
            public abstract int value() default 1;
            public static final int LIMIT = 2;
            public static enum Kind { X }
        }";

        assert_eq!(
            removed(source),
            [
                "abstract", "public", "abstract", "public", "static", "final", "public", "static"
            ]
        );
    }

    #[test]
    fn nested_interfaces_enums_records_and_annotations_lose_static() {
        let source = "class A {
            static interface I {}
            static enum E { X }
            static record R() {}
            static @interface N {}
            static class C {}
            static final int X = 1;
            final void m() {}
        }";

        assert_eq!(removed(source), ["static", "static", "static", "static"]);
    }

    #[test]
    fn final_classes_records_and_plain_enums_imply_final_methods() {
        let final_class = "final class A { public final void m() {} final int x = 1; }";
        let record = "record R() { final void m() {} }";
        let plain_enum = "enum E { X; private E() {} final void m() {} }";
        let bodied_enum = "enum E { X {}; private E() {} final void m() {} }";

        assert_eq!(removed(final_class), ["final"]);
        assert_eq!(removed(record), ["final"]);
        assert_eq!(removed(plain_enum), ["private", "final"]);
        assert_eq!(removed(bodied_enum), ["private"]);
    }

    #[test]
    fn local_and_anonymous_types_follow_the_same_rules() {
        let source = "class A {
            void f() {
                abstract interface L {}
                enum M { X; private M() {} }
                Object o = new Object() { static enum Inner { Y } };
            }
        }";

        assert_eq!(removed(source), ["abstract", "private", "static"]);
    }

    #[test]
    fn modifiers_that_say_something_stay() {
        let source = "class A {
            public static final int X = 1;
            protected abstract static class B { public final void m() {} }
            private A() {}
        }";

        assert_eq!(removed(source), Vec::<String>::new());
    }
}
