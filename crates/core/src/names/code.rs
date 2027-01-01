//! Findings in code.

use super::entry::{Explained, only};

pub(super) const CODE: [Explained; 14] = [
    Explained {
        id: "forbidden-layer-imports",
        rule: "layers",
        what: Some("an import of a layer that the importer's `may_import` does not list"),
        why: "A layer stays replaceable and testable only while it knows the layers it was given and no others.",
        example: "src/domain/order.ts, in layer `domain`:\n  import { rows } from \"../db/orders\";",
        see: "https://github.com/import-js/eslint-plugin-import/blob/main/docs/rules/no-restricted-paths.md",
    },
    Explained {
        id: "forbidden-packages",
        rule: "layers",
        what: Some("an import of a package that the layer's `deny_packages` lists"),
        why: "A package is a dependency like a layer is. A domain that imports an HTTP client depends on HTTP.",
        example: "src/domain/order.ts, where `domain` has deny_packages = [\"axios\"]:\n  import axios from \"axios\";",
        see: "",
    },
    only(
        "cycles",
        "Files in a loop cannot be understood, tested or moved one at a time, and one of them runs before what it \
         imports is ready. Loops through types alone are `type-cycles`.",
        "a.ts: import { b } from \"./b\";\nb.ts: import { a } from \"./a\";",
        "https://github.com/import-js/eslint-plugin-import/blob/main/docs/rules/no-cycle.md",
    ),
    only(
        "type-cycles",
        "Nothing loops at run time, so this only warns. The files still cannot be moved or read apart.",
        "a.ts: import type { B } from \"./b\";\nb.ts: import type { A } from \"./a\";",
        "",
    ),
    only(
        "unresolved",
        "The import fails when the code is built or run. A file that git ignores counts as generated.",
        "import { total } from \"./totl\";",
        "https://github.com/import-js/eslint-plugin-import/blob/main/docs/rules/no-unresolved.md",
    ),
    only(
        "package-paths",
        "A relative path reaches past what the other package exports, and breaks when either package moves.",
        "packages/web/src/app.ts: import { parse } from \"../../core/src/parse\";",
        "https://github.com/import-js/eslint-plugin-import/blob/main/docs/rules/no-relative-packages.md",
    ),
    only(
        "coupling",
        "Each folder with an archagent.toml has rules of its own. The import ties code that is judged apart. It may \
         be wanted, so this states the fact and names no fix.",
        "",
        "",
    ),
    only(
        "complexity",
        "Nested branches and loops cost a reader more than a long flat function. The limit is `max_cognitive`, \
         15 by default: complexity = { level = \"warn\", max_cognitive = 10 }.",
        "",
        "",
    ),
    Explained {
        id: "any-crossings",
        rule: "types:any-crossing",
        what: Some("an `any` that enters from another layer, a package, a global or a caller"),
        why: "An `any` turns off type checks for all that it touches. An `any` that starts and stays inside a layer \
              is a linter's concern.",
        example: "const order = JSON.parse(text);",
        see: "",
    },
    Explained {
        id: "unchecked-files",
        rule: "types:any-crossing",
        what: Some("a TypeScript file that no `tsconfig.json` includes"),
        why: "Without a project the types of the file are unknown, so an `any` in it would pass unseen.",
        example: "",
        see: "",
    },
    only(
        "signature:conflicting-truth",
        "Two constants of one name and different values: a change to one leaves the other wrong.",
        "a.ts: export const MAX_RETRIES = 3;\nb.ts: export const MAX_RETRIES = 5;",
        "",
    ),
    only(
        "signature:duplicate-definition",
        "A copy has to be changed wherever the original is, and nothing says so.",
        "a.ts: export const TIMEOUT_MS = 5000;\nb.ts: export const TIMEOUT_MS = 5000;",
        "",
    ),
    only("signature:shadowing", "A reader takes the name for the thing it meant before.", "", ""),
    only(
        "signature:homonym",
        "In one context a word should mean one thing. If both names are right, put the files in separate \
         [[context]] blocks.",
        "",
        "",
    ),
];
