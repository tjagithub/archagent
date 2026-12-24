//! The questions a type rule asks about one file.

use std::path::Path;

use serde_json::json;

use super::{Server, ServerError, Snapshot, Type, canonical, decode};

/// `TypeFlags.Any`, which also marks the type of what did not resolve.
const ANY: u64 = 1;
/// `SignatureKind.Call`.
const CALL: u8 = 0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Looseness {
    pub any: bool,
    /// A function whose every declared signature returns `any`.
    pub returns_any: bool,
}

impl Server {
    /// What is at each position, asked for in one request where the types allow.
    pub fn looseness(
        &mut self,
        snapshot: &Snapshot,
        project: u64,
        file: &Path,
        positions: &[u32],
    ) -> Result<Vec<Looseness>, ServerError> {
        const METHOD: &str = "getTypesAtPositions";
        if positions.is_empty() {
            return Ok(Vec::new());
        }
        let params =
            json!({ "snapshot": snapshot.id, "project": project, "file": canonical(file), "positions": positions });
        let types: Vec<Option<Type>> = decode(METHOD, self.0.call(METHOD, params)?)?;
        types.into_iter().map(|t| t.map_or(Ok(Looseness::default()), |t| self.judge(snapshot, project, t))).collect()
    }

    fn judge(&mut self, snapshot: &Snapshot, project: u64, of: Type) -> Result<Looseness, ServerError> {
        if of.flags & ANY != 0 {
            return Ok(Looseness { any: true, returns_any: false });
        }
        const METHOD: &str = "getSignaturesOfType";
        let params = json!({ "snapshot": snapshot.id, "project": project, "type": of.id, "kind": CALL });
        let signatures: Option<Vec<Signature>> = decode(METHOD, self.0.call(METHOD, params)?)?;
        let signatures = signatures.unwrap_or_default();
        let mut returns_any = !signatures.is_empty();
        for signature in signatures {
            if !returns_any {
                break;
            }
            const RETURN: &str = "getReturnTypeOfSignature";
            let params = json!({ "snapshot": snapshot.id, "project": project, "objectId": signature.id });
            let answer: Option<Type> = decode(RETURN, self.0.call(RETURN, params)?)?;
            returns_any = answer.is_some_and(|t| t.flags & ANY != 0);
        }
        Ok(Looseness { any: false, returns_any })
    }
}

#[derive(serde::Deserialize)]
struct Signature {
    id: u64,
}
