//! The templates that ship with archagent.

use super::detect::Kind;

pub struct Builtin {
    pub name: &'static str,
    pub about: &'static str,
    /// The workspace whose packages become contexts and layers; none for a fixed template.
    pub kind: Option<Kind>,
    pub text: &'static str,
}

const STRICT: &str = "\n[modules]\nlayers = { level = \"enforce\" }\ncycles = { level = \"enforce\" }\n";

pub const BUILT_IN: &[Builtin] = &[
    Builtin {
        name: "rust-workspace",
        about: "one layer per Cargo workspace member, importing the members it depends on",
        kind: Some(Kind::Cargo),
        text: STRICT,
    },
    Builtin {
        name: "ts-monorepo",
        about: "one layer per pnpm or npm workspace package, importing the packages it depends on",
        kind: Some(Kind::Js),
        text: STRICT,
    },
    Builtin {
        name: "hexagonal",
        about: "domain, application and adapters folders: dependencies point inward",
        kind: None,
        text: concat!(
            "\n[modules]\nlayers = { level = \"enforce\" }\ncycles = { level = \"enforce\" }\n",
            "\n[[layer]]\nname = \"domain\"\npaths = [\"**/domain/**\"]\n",
            "\n[[layer]]\nname = \"application\"\npaths = [\"**/application/**\"]\nmay_import = [\"domain\"]\n",
            "\n[[layer]]\nname = \"adapters\"\npaths = [\"**/adapters/**\", \"**/infrastructure/**\"]\n",
            "may_import = [\"application\", \"domain\"]\n",
        ),
    },
];
