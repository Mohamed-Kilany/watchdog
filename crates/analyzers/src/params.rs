//! Analyzer parameter defaults and JSON Schema validation.

use serde_json::{Map, Value};

use crate::error::{AnalyzerError, Result};

/// Merge analyzer defaults with user-supplied parameters.
///
/// Both values must be JSON objects (the contract for analyzer parameters).
/// User fields win; nested objects are replaced, not deep-merged, so a caller
/// always sees exactly what it supplied over the documented defaults.
#[must_use]
pub fn merge_defaults(defaults: &Value, supplied: &Value) -> Value {
    match (defaults, supplied) {
        (Value::Object(base), Value::Object(overrides)) => {
            let mut merged = base.clone();
            for (key, value) in overrides {
                merged.insert(key.clone(), value.clone());
            }
            Value::Object(merged)
        }
        _ => supplied.clone(),
    }
}

/// Validate `params` against an analyzer's JSON Schema.
pub fn validate_params(analyzer: &str, schema: &Value, params: &Value) -> Result<()> {
    let compiled = jsonschema::validator_for(schema).map_err(|e| AnalyzerError::InvalidSchema {
        analyzer: analyzer.to_string(),
        message: e.to_string(),
    })?;
    if compiled.is_valid(params) {
        return Ok(());
    }
    let mut lines = Vec::new();
    for error in compiled.iter_errors(params) {
        lines.push(format!("{}: {error}", error.instance_path()));
        if lines.len() == 8 {
            lines.push("further errors omitted".to_string());
            break;
        }
    }
    Err(AnalyzerError::InvalidParams {
        analyzer: analyzer.to_string(),
        message: lines.join("; "),
    })
}

/// Require a JSON object, returning an empty object for `null`.
pub fn object_or_empty(value: &Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map.clone()),
        Value::Null => Ok(Map::new()),
        other => Err(AnalyzerError::Message(format!(
            "analyzer parameters must be a JSON object, got {}",
            json_type(other)
        ))),
    }
}

fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_are_overridden_shallowly() {
        let defaults = json!({"chunk_size": 262144, "mode": "fast"});
        let supplied = json!({"chunk_size": 4096});
        assert_eq!(
            merge_defaults(&defaults, &supplied),
            json!({"chunk_size": 4096, "mode": "fast"})
        );
    }

    #[test]
    fn schema_accepts_and_rejects() {
        let schema = json!({
            "type": "object",
            "properties": {"chunk_size": {"type": "integer", "minimum": 1}},
            "required": ["chunk_size"],
            "additionalProperties": false
        });
        validate_params("sample", &schema, &json!({"chunk_size": 10})).expect("valid");
        let err = validate_params("sample", &schema, &json!({"chunk_size": 0}))
            .expect_err("minimum must be enforced");
        assert!(matches!(err, AnalyzerError::InvalidParams { .. }));
    }

    #[test]
    fn non_object_params_are_rejected() {
        let err = object_or_empty(&json!(5)).expect_err("number is not an object");
        assert!(matches!(err, AnalyzerError::Message(_)));
        assert!(object_or_empty(&Value::Null)
            .expect("null is empty")
            .is_empty());
    }
}
