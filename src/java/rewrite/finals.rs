use std::collections::HashSet;

use crate::{
    config::JavaStyle,
    java::{
        lexer::Lexed,
        syntax::{Child, Node, NodeKind, is_type_decl},
    },
};

const UPDATE_OPERATORS: [&str; 2] = ["++", "--"];

pub fn plan(lexed: &Lexed<'_>, tree: &Node, java: &JavaStyle) -> HashSet<usize> {
    let mut targets = HashSet::new();

    if !java.final_locals && !java.final_parameters && !java.final_catch_parameters {
        return targets;
    }

    let planner = Planner {
        lexed,
        locals: java.final_locals,
        parameters: java.final_parameters,
        catch_parameters: java.final_catch_parameters,
    };

    planner.members(tree, &mut targets);
    targets
}

struct Planner<'a> {
    lexed: &'a Lexed<'a>,
    locals: bool,
    parameters: bool,
    catch_parameters: bool,
}

impl Planner<'_> {
    fn members(&self, container: &Node, targets: &mut HashSet<usize>) {
        for member in container.nodes() {
            if is_type_decl(member.kind) {
                for body in member
                    .nodes()
                    .filter(|node| matches!(node.kind, NodeKind::ClassBody | NodeKind::EnumBody))
                {
                    self.members(body, targets);
                }
            } else {
                self.unit(member, targets);
            }
        }
    }

    fn unit(&self, unit: &Node, targets: &mut HashSet<usize>) {
        let assigned = self.assigned_names(unit);

        if self.parameters
            && matches!(unit.kind, NodeKind::MethodDecl | NodeKind::ConstructorDecl)
            && unit.child(NodeKind::Block).is_some()
            && let Some(params) = unit.child(NodeKind::Params)
        {
            for param in params.children_of(NodeKind::Param) {
                if let Some(token) = self.final_candidate(param, &assigned) {
                    targets.insert(token);
                }
            }
        }

        if self.catch_parameters {
            unit.walk(&mut |node| {
                if node.kind == NodeKind::CatchClause
                    && let Some(token) = self.catch_candidate(node, &assigned)
                {
                    targets.insert(token);
                }
            });
        }

        if !self.locals {
            return;
        }

        unit.walk(&mut |node| match node.kind {
            NodeKind::ForInit => {}

            NodeKind::ForEachStmt => {
                if let Some(token) = self.final_candidate(node, &assigned) {
                    targets.insert(token);
                }

                self.locals_in(node, &assigned, targets);
            }

            _ => self.locals_in(node, &assigned, targets),
        });
    }

    fn locals_in(&self, node: &Node, assigned: &HashSet<String>, targets: &mut HashSet<usize>) {
        for statement in node.children_of(NodeKind::LocalVar) {
            if let Some(token) = self.local_candidate(statement, assigned) {
                targets.insert(token);
            }
        }
    }

    fn local_candidate(&self, statement: &Node, assigned: &HashSet<String>) -> Option<usize> {
        if self.is_final(statement) {
            return None;
        }

        let declarators: Vec<&Node> = statement.children_of(NodeKind::VarDeclarator).collect();
        let all_safe = declarators.iter().all(|declarator| {
            let initialized = declarator
                .direct_tokens()
                .any(|token| self.lexed.text(token) == "=");
            let unassigned = declarator
                .direct_tokens()
                .next()
                .is_some_and(|name| !assigned.contains(self.lexed.text(name)));
            initialized && unassigned
        });

        if !all_safe || declarators.is_empty() {
            return None;
        }
        statement.child(NodeKind::Type)?.first_token()
    }

    fn catch_candidate(&self, clause: &Node, assigned: &HashSet<String>) -> Option<usize> {
        if self.is_final(clause) {
            return None;
        }

        let catch_type = clause.child(NodeKind::CatchType)?;
        let name = clause
            .direct_tokens()
            .map(|token| self.lexed.text(token))
            .find(|text| !matches!(*text, "catch" | "(" | ")"))?;

        if assigned.contains(name) {
            return None;
        }
        catch_type.first_token()
    }

    fn final_candidate(&self, node: &Node, assigned: &HashSet<String>) -> Option<usize> {
        if self.is_final(node) {
            return None;
        }

        let ty = node.child(NodeKind::Type)?;
        let mut after_type = false;
        let mut name = None;

        for child in &node.children {
            match child {
                Child::Node(inner) if std::ptr::eq(inner, ty) => after_type = true,

                Child::Token(token) if after_type && name.is_none() => {
                    let text = self.lexed.text(*token);

                    if text != "..." {
                        name = Some(text);
                    }
                }

                _ => {}
            }
        }

        let name = name?;

        if name == "this" || assigned.contains(name) {
            return None;
        }
        ty.first_token()
    }

    fn is_final(&self, node: &Node) -> bool {
        node.child(NodeKind::Modifiers).is_some_and(|modifiers| {
            modifiers
                .direct_tokens()
                .any(|token| self.lexed.text(token) == "final")
        })
    }

    fn assigned_names(&self, unit: &Node) -> HashSet<String> {
        let mut names = HashSet::new();

        unit.walk(&mut |node| {
            let target = match node.kind {
                NodeKind::Assign => node.nodes().next(),

                NodeKind::Prefix | NodeKind::Postfix => {
                    let updates = node
                        .direct_tokens()
                        .any(|token| UPDATE_OPERATORS.contains(&self.lexed.text(token)));
                    if updates { node.nodes().next() } else { None }
                }

                _ => None,
            };

            if let Some(name) = target.and_then(|target| self.target_name(target)) {
                names.insert(name);
            }
        });
        names
    }

    fn target_name(&self, target: &Node) -> Option<String> {
        let mut current = target;

        while current.kind == NodeKind::Paren {
            current = current.nodes().next()?;
        }
        (current.kind == NodeKind::Name)
            .then(|| current.first_token())
            .flatten()
            .map(|token| self.lexed.text(token).to_owned())
    }
}
