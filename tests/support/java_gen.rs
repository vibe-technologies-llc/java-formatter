use proptest::{
    prelude::*,
    strategy::{BoxedStrategy, Just, Strategy},
};

const NAMES: [&str; 8] = ["a", "b", "c", "x", "y", "value", "count", "items"];
const BINARY: [&str; 18] = [
    "+", "-", "*", "/", "%", "&&", "||", "==", "!=", "<", ">", "<=", ">=", "&", "|", "^", "<<",
    ">>>",
];
const TYPES: [&str; 6] = [
    "int",
    "long",
    "String",
    "var",
    "List<String>",
    "Map<String, Integer>",
];

fn name() -> impl Strategy<Value = String> {
    prop::sample::select(&NAMES[..]).prop_map(str::to_owned)
}

fn comment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z ]{1,12}".prop_map(|text| format!("// {}", text.trim_end())),
        "[a-z ]{1,12}".prop_map(|text| format!("/* {text} */")),
    ]
}

fn literal() -> impl Strategy<Value = String> {
    prop_oneof![
        (0u32..100_000).prop_map(|value| value.to_string()),
        (0u32..1000).prop_map(|value| format!("{value}l")),
        "[a-z ]{0,30}".prop_map(|text| format!("\"{text}\"")),
        Just("true".to_owned()),
        Just("null".to_owned()),
        Just("'c'".to_owned()),
        Just("0x1F".to_owned()),
        Just("1_000.5e3".to_owned()),
    ]
}

pub fn expression() -> BoxedStrategy<String> {
    let leaf = prop_oneof![name(), literal()];
    leaf.prop_recursive(4, 48, 6, |inner| {
        let argument = prop_oneof![
            4 => inner.clone(),
            1 => (name(), inner.clone()).prop_map(|(param, body)| format!("{param} -> {body}")),
            1 => (name(), inner.clone()).prop_map(|(param, body)| format!("({param}) -> {{ return {body}; }}")),
        ];
        let args = prop::collection::vec(argument, 0..5).prop_map(|args| args.join(", "));
        prop_oneof![
            (inner.clone(), prop::sample::select(&BINARY[..]), inner.clone())
                .prop_map(|(left, op, right)| format!("{left} {op} {right}")),
            inner.clone().prop_map(|expr| format!("({expr})")),
            (name(), args.clone()).prop_map(|(name, args)| format!("{name}({args})")),
            (name(), prop::collection::vec((name(), args.clone()), 1..6)).prop_map(|(base, calls)| {
                let chain: String = calls.iter().flat_map(|(method, args)| [".", method, "(", args, ")"]).collect();
                format!("{base}{chain}")
            }),
            (inner.clone(), inner.clone(), inner.clone())
                .prop_map(|(condition, yes, no)| format!("{condition} ? {yes} : {no}")),
            inner.clone().prop_map(|expr| format!("!{expr}")),
            inner.clone().prop_map(|expr| format!("(int) {expr}")),
            args.clone().prop_map(|args| format!("new ArrayList<>({args})")),
            (name(), inner.clone()).prop_map(|(array, index)| format!("{array}[{index}]")),
            name().prop_map(|value| format!("{value} instanceof String text && text.isEmpty()")),
            prop::collection::vec(inner.clone(), 0..8).prop_map(|items| format!("new int[] {{{}}}", items.join(", "))),
            (comment(), inner).prop_map(|(comment, expr)| {
                if comment.starts_with("//") { format!("{comment}\n{expr}") } else { format!("{comment} {expr}") }
            }),
        ]
    })
    .boxed()
}

fn statement() -> BoxedStrategy<String> {
    let simple = prop_oneof![
        (prop::sample::select(&TYPES[..]), name(), expression())
            .prop_map(|(ty, name, value)| format!("{ty} {name} = {value};")),
        (name(), expression()).prop_map(|(name, value)| format!("{name} = {value};")),
        (name(), expression()).prop_map(|(name, value)| format!("{name} += {value};")),
        name().prop_map(|name| format!("{name}++;")),
        (name(), prop::collection::vec(expression(), 0..4))
            .prop_map(|(name, args)| format!("{name}({});", args.join(", "))),
        expression().prop_map(|value| format!("return {value};")),
        expression().prop_map(|value| format!("assert {value};")),
        expression().prop_map(|value| format!("assertEquals({value}, 1);")),
        Just("break;".to_owned()),
        Just(";".to_owned()),
    ];
    simple
        .prop_recursive(3, 24, 4, |inner| {
            let block = prop::collection::vec(inner.clone(), 0..4)
                .prop_map(|body| format!("{{ {} }}", body.join("\n")));
            prop_oneof![
                (expression(), block.clone())
                    .prop_map(|(condition, body)| format!("if ({condition}) {body}")),
                (expression(), inner.clone(), inner.clone())
                    .prop_map(|(condition, yes, no)| format!("if ({condition}) {yes} else {no}")),
                (expression(), block.clone())
                    .prop_map(|(condition, body)| format!("while ({condition}) {body}")),
                (name(), expression(), inner.clone()).prop_map(|(name, limit, body)| format!(
                    "for (int {name} = 0; {name} < {limit}; {name}++) {body}"
                )),
                (name(), block.clone())
                    .prop_map(|(name, body)| format!("for (var {name} : items) {body}")),
                (block.clone(), name(), block.clone()).prop_map(|(body, name, handler)| format!(
                    "try {body} catch (Exception {name}) {handler}"
                )),
                (
                    expression(),
                    prop::collection::vec((literal(), inner.clone()), 1..4)
                )
                    .prop_map(|(subject, cases)| {
                        let arms: String = cases
                            .iter()
                            .enumerate()
                            .flat_map(|(index, (_, body))| {
                                [
                                    "case ".to_owned(),
                                    index.to_string(),
                                    " -> { ".to_owned(),
                                    body.clone(),
                                    " }\n".to_owned(),
                                ]
                            })
                            .collect();
                        format!("switch ({subject}) {{ {arms} default -> {{}} }}")
                    }),
                (comment(), inner.clone()).prop_map(|(comment, body)| format!("{comment}\n{body}")),
                (inner.clone(), comment())
                    .prop_map(|(body, comment)| format!("{body} {comment}\n")),
                block,
            ]
        })
        .boxed()
}

fn separator() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => Just("\n".to_owned()),
        1 => Just(" ".to_owned()),
        1 => Just("\n\n".to_owned()),
        1 => Just("\n\n\n\n".to_owned()),
    ]
}

fn annotations() -> impl Strategy<Value = String> {
    prop::collection::vec(
        (
            prop::sample::select(
                &[
                    "@Override",
                    "@Deprecated",
                    "@SuppressWarnings(\"unchecked\")",
                    "@Tag(\"a\")",
                    "@Tag(\"long\")",
                    "@a.b.Nullable",
                    "@Ok /* c */",
                    "@Pair(a = 1, b = 2)",
                    "@Pair(c = 3, /* x */ a = 1)",
                ][..],
            ),
            prop::sample::select(&[" ", "\n"][..]),
        ),
        0..4,
    )
    .prop_map(|annotations| {
        annotations
            .iter()
            .flat_map(|(annotation, gap)| [*annotation, *gap])
            .collect()
    })
}

fn method() -> impl Strategy<Value = String> {
    (
        annotations(),
        prop::sample::select(
            &[
                "public ",
                "private static ",
                "final protected ",
                "",
                "@Override public ",
            ][..],
        ),
        name(),
        prop::collection::vec(
            (annotations(), prop::sample::select(&TYPES[..4]), name()),
            0..4,
        ),
        prop::collection::vec((statement(), separator()), 0..8),
    )
        .prop_map(|(annotations, modifiers, name, params, body)| {
            let params: Vec<String> = params
                .iter()
                .enumerate()
                .map(|(index, (annotations, ty, param))| {
                    let ty = if *ty == "var" { "int" } else { ty };
                    format!("{annotations}{ty} {param}{index}")
                })
                .collect();
            let body: String = body
                .iter()
                .flat_map(|(statement, gap)| [statement.as_str(), gap.as_str()])
                .collect();
            format!(
                "{annotations}{modifiers}Object {name}({}) {{\n{body}}}",
                params.join(", ")
            )
        })
}

fn member() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => method(),
        1 => (name(), expression()).prop_map(|(name, value)| format!("static final Object {name}_FIELD = {value};")),
        1 => (name(), prop::collection::vec(name(), 1..5))
            .prop_map(|(name, constants)| format!("enum E{name} {{ {} }}", constants.join(", ").to_uppercase())),
        1 => name().prop_map(|name| format!("record R{name}(int a, String b) {{}}")),
        1 => Just("@interface Pair { int c(); int b() default 0; int a(); }".to_owned()),
        1 => comment().prop_map(|comment| format!("{comment}\n")),
    ]
}

pub fn compilation_unit() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(
            prop::sample::select(
                &[
                    "java.util.List",
                    "java.util.Map",
                    "java.io.File",
                    "javax.swing.JPanel",
                    "static java.lang.Math.max",
                ][..],
            ),
            0..5,
        ),
        prop::collection::vec((member(), separator()), 0..6),
    )
        .prop_map(|(imports, members)| {
            let imports: String = imports
                .iter()
                .flat_map(|import| ["import ", import, ";\n"])
                .collect();
            let members: String = members
                .iter()
                .flat_map(|(member, gap)| [member.as_str(), gap.as_str()])
                .collect();
            format!("package generated;\n\n{imports}\npublic class Generated {{\n{members}}}\n")
        })
}
