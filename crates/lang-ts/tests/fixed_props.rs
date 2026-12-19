//! A value is fixed exactly when every part of it is: one call anywhere makes it computed.

use archagent_lang_ts::analyze;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

/// Every container and operator the adapter sees through. `@` stands for a part.
const FORMS: &[&str] = &[
    "(@ + @)",
    "(@ && @)",
    "(@ ?? @)",
    "(@ ? @ : @)",
    "(-(@))",
    "(@ as unknown)",
    "`a${@}b${@}`",
    "[@, , @]",
    "[...[@], @]",
    "[@][@]",
    "({ a: @, [@]: @ })",
    "({ ...@, b: @ })",
    "({ a: @ }).a",
    "new Set([@])",
    "Object.freeze(@)",
];

const LITERALS: &[&str] = &["1", "2n", "'s'", "true", "null", "/x/g", "undefined", "NaN", "Infinity"];

fn expression() -> impl Strategy<Value = String> {
    let form = || prop::sample::select(FORMS);
    form().prop_map(str::to_string).prop_recursive(3, 24, 3, move |inner| {
        (form(), prop::collection::vec(inner, 3)).prop_map(|(form, parts)| {
            let mut parts = parts.into_iter();
            fill(form, |_| parts.next().unwrap_or_else(|| "@".into()))
        })
    })
}

fn fill(form: &str, mut part: impl FnMut(usize) -> String) -> String {
    let mut pieces = form.split('@');
    let mut out = pieces.next().unwrap_or_default().to_string();
    for (i, piece) in pieces.enumerate() {
        out.push_str(&part(i));
        out.push_str(piece);
    }
    out
}

fn is_fixed(expr: &str) -> Result<bool, TestCaseError> {
    let f = analyze("src/a.ts", &format!("const value = {expr};"));
    prop_assert!(f.parse_errors.is_empty(), "{:?}\n{expr}", f.parse_errors);
    Ok(f.defs[0].fixed)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn one_computed_part_makes_the_whole_value_computed(
        form in expression(),
        literals in prop::collection::vec(prop::sample::select(LITERALS), 1..8),
        at in any::<prop::sample::Index>(),
    ) {
        let literal = |i: usize| literals[i % literals.len()].to_string();
        prop_assert!(is_fixed(&fill(&form, literal))?, "{}", fill(&form, literal));
        let at = at.index(form.matches('@').count());
        let computed = fill(&form, |i| if i == at { "load()".into() } else { literal(i) });
        prop_assert!(!is_fixed(&computed)?, "{computed}");
    }
}
