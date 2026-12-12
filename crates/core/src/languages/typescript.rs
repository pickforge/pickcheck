use crate::language::{GrammarInfo, Language};

use super::{LanguageDef, javascript};

pub(super) const DEF: LanguageDef = LanguageDef {
    language: Language::TypeScript,
    config_name: "typescript",
    coverage_name: "typescript",
    extensions: &["ts", "mts", "cts"],
    grammar: || tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
    grammar_info: Some(GrammarInfo {
        language: "typescript/tsx",
        grammar: "tree-sitter-typescript",
        version: "0.23.2",
    }),
    coverage_ignored: &["accessibility_modifier", "conditional_type", "switch_body"],
    ..javascript::DEF
};
