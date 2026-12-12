use tree_sitter::Language as TsLanguage;

use crate::language::{GrammarInfo, Language};

use super::LanguageDef;

pub(super) fn grammar() -> TsLanguage {
    tree_sitter_svelte_ng::LANGUAGE.into()
}

pub(super) const DEF: LanguageDef = LanguageDef {
    language: Language::Svelte,
    config_name: "svelte",
    coverage_name: "svelte",
    extensions: &["svelte"],
    grammar,
    grammar_info: Some(GrammarInfo {
        language: "svelte",
        grammar: "tree-sitter-svelte-ng",
        version: "1.0.2",
    }),
    svelte_component: true,
    coverage_classified: &[
        "if",
        "else if",
        "catch",
        "if_statement",
        "if_start",
        "else_if_start",
        "each_start",
        "await_start",
        "catch_start",
    ],
    coverage_ignored: &["catch_block", "else_if_block", "if_end"],
    ..LanguageDef::EMPTY
};
