//! Helpers to read params and build results and errors.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::protocol::{ENGINE_ERROR, INVALID_PARAMS, RpcError};

pub(crate) fn rpc_error(code: i64, e: impl std::fmt::Display) -> RpcError {
    RpcError { code, message: e.to_string() }
}

pub(crate) fn params<T: DeserializeOwned>(v: Value) -> Result<T, RpcError> {
    serde_json::from_value(v).map_err(|e| rpc_error(INVALID_PARAMS, e))
}

pub(crate) fn ok<T: Serialize>(v: T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(|e| rpc_error(ENGINE_ERROR, e))
}
