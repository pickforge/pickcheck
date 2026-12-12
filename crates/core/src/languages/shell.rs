use crate::language::{GrammarInfo, Language};

use super::{LanguageDef, UnfieldedHeader};

pub(super) const DEF: LanguageDef = LanguageDef {
    language: Language::Shell,
    config_name: "shell",
    coverage_name: "shell",
    extensions: &["sh", "bash"],
    grammar: || tree_sitter_bash::LANGUAGE.into(),
    grammar_info: Some(GrammarInfo {
        language: "shell",
        grammar: "tree-sitter-bash",
        version: "0.25.1",
    }),
    function_kinds: &["function_definition"],
    redirected_function_wrapper: Some("redirected_statement"),
    decision_kinds: &[
        "if_statement",
        "elif_clause",
        "for_statement",
        "c_style_for_statement",
        "while_statement",
        "ternary_expression",
    ],
    non_default_arm_kinds: &["case_item"],
    default_arm_wildcard: Some("*"),
    decision_operator_nodes: &[
        ("list", &["&&", "||"]),
        ("binary_expression", &["&&", "||", "-a", "-o"]),
    ],
    bool_op_operator_nodes: &[
        ("list", &["&&", "||"]),
        ("binary_expression", &["&&", "||", "-a", "-o"]),
    ],
    depth_kinds: &[
        "if_statement",
        "for_statement",
        "c_style_for_statement",
        "while_statement",
        "case_statement",
    ],
    cognitive_if_kinds: &["if_statement"],
    cognitive_then_if: true,
    cognitive_unfielded_headers: &[("case_statement", UnfieldedHeader::Never)],
    cognitive_structural: &[
        ("for_statement", "for"),
        ("c_style_for_statement", "for"),
        ("while_statement", "while"),
        ("case_statement", "switch"),
        ("ternary_expression", "ternary"),
    ],
    cognitive_sequence_operators: &[
        ("list", &["&&", "||"]),
        ("binary_expression", &["&&", "||", "-a", "-o"]),
    ],
    coverage_classified: &[
        "if",
        "elif",
        "for",
        "while",
        "case",
        "if_statement",
        "elif_clause",
        "for_statement",
        "c_style_for_statement",
        "while_statement",
        "case_statement",
        "case_item",
        "ternary_expression",
        "binary_expression",
    ],
    ..LanguageDef::EMPTY
};
