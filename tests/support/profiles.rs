pub const PROFILES: &[(&str, &[(&str, &str)])] = &[
    ("default", &[]),
    (
        "rewrites",
        &[
            ("java.final-locals", "true"),
            ("java.final-parameters", "true"),
            ("java.final-catch-parameters", "true"),
            ("java.sort-annotations", "length"),
            ("java.sort-annotation-elements", "true"),
            ("java.add-braces", "true"),
            ("java.remove-redundant-modifiers", "true"),
            ("java.blank-lines-between-members", "2"),
        ],
    ),
    ("google", &[("preset", "google")]),
    ("aosp", &[("preset", "aosp")]),
    (
        "narrow",
        &[
            ("max-width", "60"),
            ("use-tabs", "true"),
            ("java.binary-operator-position", "start"),
            ("java.indent-switch-cases", "false"),
            ("java.sort-annotations", "alphabetical"),
            ("java.trailing-commas", "add"),
            ("java.argument-wrapping", "fill"),
            ("java.javadoc-reflow", "true"),
        ],
    ),
    (
        "untouched",
        &[
            ("java.paragraphs", "false"),
            ("java.sort-imports", "false"),
            ("java.remove-unused-imports", "false"),
            ("java.sort-modifiers", "false"),
            ("java.uppercase-long-suffix", "false"),
            ("max-blank-lines", "0"),
            ("java.trailing-commas", "remove"),
        ],
    ),
];
