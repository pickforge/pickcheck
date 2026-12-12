use crate::language::{GrammarInfo, Language};

use super::{JumpLabel, LanguageDef, UnfieldedHeader};

pub(super) const DEF: LanguageDef = LanguageDef {
    language: Language::Go,
    config_name: "go",
    coverage_name: "go",
    extensions: &["go"],
    grammar: || tree_sitter_go::LANGUAGE.into(),
    grammar_info: Some(GrammarInfo {
        language: "go",
        grammar: "tree-sitter-go",
        version: "0.25.0",
    }),
    function_kinds: &["function_declaration", "method_declaration", "func_literal"],
    method_kinds: &["method_declaration"],
    receiver_method_field: Some("receiver"),
    multi_name_param_kinds: &["parameter_declaration", "variadic_parameter_declaration"],
    decision_kinds: &[
        "if_statement",
        "for_statement",
        "expression_case",
        "type_case",
        "communication_case",
    ],
    decision_operator_nodes: &[("binary_expression", &["&&", "||"])],
    bool_op_operator_nodes: &[("binary_expression", &["&&", "||"])],
    depth_kinds: &[
        "if_statement",
        "for_statement",
        "expression_switch_statement",
        "type_switch_statement",
        "select_statement",
    ],
    cognitive_if_kinds: &["if_statement"],
    cognitive_structural: &[
        ("for_statement", "for"),
        ("expression_switch_statement", "switch"),
        ("type_switch_statement", "switch"),
        ("select_statement", "select"),
    ],
    cognitive_flat: &[("goto_statement", "goto")],
    cognitive_labeled_jumps: &[
        ("break_statement", JumpLabel::NamedChild("label_name")),
        ("continue_statement", JumpLabel::NamedChild("label_name")),
    ],
    cognitive_sequence_operators: &[("binary_expression", &["&&", "||"])],
    cognitive_unfielded_headers: &[
        ("expression_switch_statement", UnfieldedHeader::Never),
        ("type_switch_statement", UnfieldedHeader::Never),
        ("select_statement", UnfieldedHeader::Never),
    ],
    coverage_classified: &[
        "if",
        "for",
        "switch",
        "case",
        "if_statement",
        "for_statement",
        "expression_switch_statement",
        "type_switch_statement",
        "expression_case",
        "type_case",
        "communication_case",
        "binary_expression",
    ],
    coverage_ignored: &[
        "default_case",
        "for_clause",
        "qualified_type",
        "type_case_repeat1",
    ],
    ..LanguageDef::EMPTY
};
