//! Validation of the JSON Schema vocabulary used by registered tool inputs.
//! Unsupported assertion keywords fail closed rather than weakening admission.
use crate::{AppError, Result};
use serde_json::Value;

/// The keywords the validator understands: assertions it checks and
/// annotations (`format` included, as in JSON Schema 2019-09 and later).
const KEYWORDS: [&str; 33] = [
    "type",
    "properties",
    "required",
    "additionalProperties",
    "enum",
    "const",
    "items",
    "minItems",
    "maxItems",
    "uniqueItems",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "pattern",
    "anyOf",
    "oneOf",
    "allOf",
    "not",
    "title",
    "description",
    "default",
    "examples",
    "$schema",
    "$id",
    "deprecated",
    "readOnly",
    "writeOnly",
    "format",
    "$comment",
    "contentMediaType",
];

/// Checks every node of `schema` up front, so a tool whose schema uses a
/// keyword the validator cannot check is refused before any call.
pub(crate) fn check_schema(schema: &Value) -> Result<()> {
    check(schema, "$", 0)
}
fn check(schema: &Value, path: &str, depth: usize) -> Result<()> {
    if depth > 32 {
        return Err(AppError::Config(format!("Tool schema nesting limit exceeded at {path}")));
    }
    if schema.is_boolean() {
        return Ok(());
    }
    let object = schema
        .as_object()
        .ok_or_else(|| AppError::Config(format!("Invalid tool schema at {path}")))?;
    if let Some(key) = object.keys().find(|key| !KEYWORDS.contains(&key.as_str())) {
        return Err(AppError::Config(format!(
            "Unsupported tool schema assertion: {key}"
        )));
    }
    if let Some(properties) = object.get("properties") {
        let properties = properties
            .as_object()
            .ok_or_else(|| AppError::Config(format!("Invalid tool schema properties at {path}")))?;
        for (name, child) in properties {
            check(child, &format!("{path}.{name}"), depth + 1)?;
        }
    }
    for key in ["additionalProperties", "items", "not"] {
        if let Some(child) = object.get(key) {
            check(child, &format!("{path}/{key}"), depth + 1)?;
        }
    }
    for key in ["anyOf", "oneOf", "allOf"] {
        if let Some(branches) = object.get(key) {
            for branch in branches
                .as_array()
                .ok_or_else(|| AppError::Config(format!("Invalid tool schema {key} at {path}")))?
            {
                check(branch, &format!("{path}/{key}"), depth + 1)?;
            }
        }
    }
    if let Some(pattern) = object.get("pattern").and_then(Value::as_str) {
        regex::Regex::new(pattern)
            .map_err(|_| AppError::Config(format!("Invalid tool schema pattern at {path}")))?;
    }
    Ok(())
}

pub(super) fn validate_arguments(schema: &Value, args: &Value) -> Result<()> {
    if !args.is_object() {
        return Err(invalid("$", "arguments must be an object"));
    }
    validate(schema, args, "$", 0)
}
fn invalid(path: &str, rule: &str) -> AppError {
    AppError::Parse(format!("Invalid tool arguments at {path}: {rule}"))
}
fn validate(schema: &Value, value: &Value, path: &str, depth: usize) -> Result<()> {
    if depth > 32 {
        return Err(invalid(path, "schema nesting limit exceeded"));
    }
    if schema == &Value::Bool(true) {
        return Ok(());
    }
    if schema == &Value::Bool(false) {
        return Err(invalid(path, "value forbidden"));
    }
    let object = schema
        .as_object()
        .ok_or_else(|| invalid(path, "invalid capability schema"))?;
    for key in object.keys() {
        if !KEYWORDS.contains(&key.as_str()) {
            return Err(AppError::Config(format!(
                "Unsupported tool schema assertion: {key}"
            )));
        }
    }
    let matches_type = |t: &str| match t {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        _ => false,
    };
    if let Some(kind) = schema.get("type") {
        let valid = kind.as_str().is_some_and(&matches_type)
            || kind
                .as_array()
                .is_some_and(|types| types.iter().any(|t| t.as_str().is_some_and(&matches_type)));
        if !valid {
            return Err(invalid(path, "wrong value type"));
        }
    }
    if schema
        .get("enum")
        .and_then(Value::as_array)
        .is_some_and(|choices| !choices.contains(value))
    {
        return Err(invalid(path, "value is not in enum"));
    }
    if schema
        .get("const")
        .is_some_and(|expected| expected != value)
    {
        return Err(invalid(path, "value differs from const"));
    }
    for (name, min, max) in [
        ("anyOf", 1, usize::MAX),
        ("oneOf", 1, 1),
        ("allOf", usize::MAX, usize::MAX),
    ] {
        if let Some(branches) = schema.get(name).and_then(Value::as_array) {
            let count = branches
                .iter()
                .filter(|branch| validate(branch, value, path, depth + 1).is_ok())
                .count();
            if if name == "allOf" {
                count != branches.len()
            } else {
                count < min || count > max
            } {
                return Err(invalid(path, name));
            }
        }
    }
    if schema
        .get("not")
        .is_some_and(|branch| validate(branch, value, path, depth + 1).is_ok())
    {
        return Err(invalid(path, "not constraint"));
    }
    if let Some(fields) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for field in required {
                let key = field
                    .as_str()
                    .ok_or_else(|| invalid(path, "invalid required schema"))?;
                if !fields.contains_key(key) {
                    return Err(invalid(path, &format!("missing required field {key}")));
                }
            }
        }
        for (key, child) in fields {
            let child_path = format!("{path}.{key}");
            if let Some(child_schema) = schema.get("properties").and_then(|props| props.get(key)) {
                validate(child_schema, child, &child_path, depth + 1)?;
            } else if let Some(extra) = schema.get("additionalProperties") {
                validate(extra, child, &child_path, depth + 1)?;
            }
        }
    }
    if let Some(items) = value.as_array() {
        check_length(schema, items.len(), "minItems", "maxItems", path)?;
        if schema["uniqueItems"] == true
            && items
                .iter()
                .enumerate()
                .any(|(i, v)| items[..i].contains(v))
        {
            return Err(invalid(path, "items must be unique"));
        }
        if let Some(item_schema) = schema.get("items") {
            for (i, item) in items.iter().enumerate() {
                validate(item_schema, item, &format!("{path}[{i}]"), depth + 1)?;
            }
        }
    }
    if let Some(text) = value.as_str() {
        check_length(schema, text.chars().count(), "minLength", "maxLength", path)?;
        if let Some(pattern) = schema["pattern"].as_str() {
            let regex =
                regex::Regex::new(pattern).map_err(|_| invalid(path, "invalid schema pattern"))?;
            if !regex.is_match(text) {
                return Err(invalid(path, "pattern mismatch"));
            }
        }
    }
    if let Some(number) = value.as_f64() {
        for key in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"] {
            if let Some(bound) = schema[key].as_f64() {
                let bad = match key {
                    "minimum" => number < bound,
                    "maximum" => number > bound,
                    "exclusiveMinimum" => number <= bound,
                    _ => number >= bound,
                };
                if bad {
                    return Err(invalid(path, key));
                }
            }
        }
    }
    Ok(())
}
fn check_length(schema: &Value, length: usize, min: &str, max: &str, path: &str) -> Result<()> {
    if schema[min].as_u64().is_some_and(|n| (length as u64) < n)
        || schema[max].as_u64().is_some_and(|n| (length as u64) > n)
    {
        return Err(invalid(path, "length outside schema bounds"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rejects_missing_wrong_type_unknown_and_out_of_range_arguments() {
        let schema = json!({"type":"object","required":["level"],"properties":{"level":{"type":"integer","minimum":0,"maximum":100},"mode":{"type":"string","enum":["system"]}},"additionalProperties":false});
        for args in [
            json!({}),
            json!([]),
            json!({"level":"30"}),
            json!({"level":101}),
            json!({"level":-1}),
            json!({"level":30,"path":"x"}),
            json!({"level":30,"mode":"app"}),
        ] {
            assert!(validate_arguments(&schema, &args).is_err(), "{args}");
        }
        validate_arguments(&schema, &json!({"level":30,"mode":"system"})).unwrap();
    }
    #[test]
    fn validates_nested_objects_unicode_lengths_and_arrays() {
        let schema = json!({"properties":{"rows":{"type":"array","minItems":1,"items":{"type":"object","required":["text"],"properties":{"text":{"type":"string","minLength":2,"maxLength":3}}}}}});
        validate_arguments(&schema, &json!({"rows":[{"text":"你好"}]})).unwrap();
        for args in [
            json!({"rows":[]}),
            json!({"rows":[{}]}),
            json!({"rows":[{"text":"你"}]}),
        ] {
            assert!(validate_arguments(&schema, &args).is_err());
        }
        assert!(validate_arguments(&json!({"$ref":"unknown"}), &json!({})).is_err());
    }
    #[test]
    fn schemas_are_checked_up_front_and_accept_annotations() {
        let annotated = json!({"type":"object","$comment":"x","properties":{"url":{"type":"string","format":"uri"},"rows":{"type":"array","items":{"type":"object","properties":{"n":{"type":"integer"}}}}}});
        check_schema(&annotated).unwrap();
        validate_arguments(&annotated, &json!({"url":"not checked as a URI"})).unwrap();
        for schema in [
            json!({"type":"object","properties":{"nested":{"$ref":"#/$defs/x"}}}),
            json!({"type":"object","$defs":{}}),
            json!({"type":"object","properties":{"a":{"anyOf":[{"type":"string"},{"patternProperties":{}}]}}}),
            json!({"type":"object","properties":{"t":{"type":"array","items":[{"type":"string"}]}}}),
            json!({"type":"object","properties":{"p":{"type":"string","pattern":"("}}}),
        ] {
            assert!(check_schema(&schema).is_err(), "{schema}");
        }
    }
}
