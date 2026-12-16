#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum NodeKind {
    CompilationUnit,
    PackageDecl,
    ImportDecl,
    ModuleDecl,
    ModuleBody,
    ModuleDirective,
    ClassDecl,
    InterfaceDecl,
    EnumDecl,
    RecordDecl,
    AnnotationDecl,
    Modifiers,
    Annotation,
    AnnotationArgs,
    ElementValuePair,
    ElementValueArray,
    TypeParams,
    TypeParam,
    TypeArgs,
    Type,
    Wildcard,
    Dims,
    ExtendsClause,
    ImplementsClause,
    PermitsClause,
    ThrowsClause,
    ClassBody,
    EnumBody,
    EnumConstant,
    RecordHeader,
    RecordComponent,
    FieldDecl,
    MethodDecl,
    ConstructorDecl,
    CompactConstructor,
    Initializer,
    EmptyMember,
    Params,
    Param,
    VarDeclarator,
    DefaultValue,
    Block,
    LocalVar,
    LocalClass,
    ExprStmt,
    IfStmt,
    WhileStmt,
    DoStmt,
    ForStmt,
    ForEachStmt,
    ForInit,
    ForUpdate,
    TryStmt,
    Resources,
    Resource,
    CatchClause,
    CatchType,
    FinallyClause,
    SwitchStmt,
    SwitchBody,
    SwitchRule,
    SwitchGroup,
    SwitchLabel,
    Guard,
    ReturnStmt,
    BreakStmt,
    ContinueStmt,
    ThrowStmt,
    YieldStmt,
    SyncStmt,
    LabeledStmt,
    AssertStmt,
    EmptyStmt,
    Literal,
    Name,
    FieldAccess,
    MethodCall,
    Args,
    NewObject,
    NewArray,
    ArrayInit,
    ArrayAccess,
    Cast,
    Prefix,
    Postfix,
    Binary,
    InstanceOf,
    Conditional,
    Assign,
    Lambda,
    LambdaParams,
    MethodRef,
    Paren,
    SwitchExpr,
    This,
    ClassLit,
    TypePattern,
    RecordPattern,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Child {
    Node(Node),
    Token(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: NodeKind,
    pub children: Vec<Child>,
}

impl Node {
    pub fn new(kind: NodeKind, children: Vec<Child>) -> Self {
        Self { kind, children }
    }

    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|child| match child {
            Child::Node(node) => Some(node),
            Child::Token(_) => None,
        })
    }

    pub fn direct_tokens(&self) -> impl Iterator<Item = usize> + '_ {
        self.children.iter().filter_map(|child| match child {
            Child::Token(index) => Some(*index),
            Child::Node(_) => None,
        })
    }

    pub fn child(&self, kind: NodeKind) -> Option<&Node> {
        self.nodes().find(|node| node.kind == kind)
    }

    pub fn children_of(&self, kind: NodeKind) -> impl Iterator<Item = &Node> {
        self.nodes().filter(move |node| node.kind == kind)
    }

    pub fn first_token(&self) -> Option<usize> {
        self.children.iter().find_map(|child| match child {
            Child::Token(index) => Some(*index),
            Child::Node(node) => node.first_token(),
        })
    }

    pub fn last_token(&self) -> Option<usize> {
        self.children.iter().rev().find_map(|child| match child {
            Child::Token(index) => Some(*index),
            Child::Node(node) => node.last_token(),
        })
    }

    pub fn tokens(&self) -> Vec<usize> {
        let mut out = Vec::new();

        self.collect_tokens(&mut out);
        out
    }

    fn collect_tokens(&self, out: &mut Vec<usize>) {
        let mut stack: Vec<&Child> = self.children.iter().rev().collect();

        while let Some(child) = stack.pop() {
            match child {
                Child::Token(index) => out.push(*index),
                Child::Node(node) => stack.extend(node.children.iter().rev()),
            }
        }
    }

    pub fn walk(&self, visit: &mut impl FnMut(&Node)) {
        let mut stack = vec![self];

        while let Some(node) = stack.pop() {
            visit(node);
            stack.extend(node.nodes().collect::<Vec<_>>().into_iter().rev());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.first_token().is_none()
    }
}

pub fn is_type_decl(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::ClassDecl
            | NodeKind::InterfaceDecl
            | NodeKind::EnumDecl
            | NodeKind::RecordDecl
            | NodeKind::AnnotationDecl
    )
}
