use crate::language::Language;

use super::{LanguageDef, typescript};

pub(super) const DEF: LanguageDef = LanguageDef {
    language: Language::Tsx,
    config_name: "typescript",
    coverage_name: "tsx",
    extensions: &["tsx"],
    grammar: || tree_sitter_typescript::LANGUAGE_TSX.into(),
    grammar_info: None,
    ..typescript::DEF
};
