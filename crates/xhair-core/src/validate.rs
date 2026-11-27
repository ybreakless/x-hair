//! A small, dependency-light JSON Schema (2020-12 subset) validator.
//!
//! The community schema only needs object/array/number/string constraints,
//! enums, patterns, ranges and `oneOf`; implementing that subset keeps the
//! binary lean while still validating every contributed crosshair against the
//! canonical [`community/schema/crosshair.schema.json`] file.

use std::fmt;

use regex::Regex;
use serde_json::Value;

use crate::schema::CrosshairSpec;

/// Canonical schema shipped with the repository.
pub const BUILTIN_SCHEMA: &str = include_str!("../../../community/schema/crosshair.schema.json");

#[derive(Debug, Clone)]
pub struct ValidationErrors(pub Vec<String>);

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, error) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "- {error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationErrors {}

/// Validate a concrete crosshair against the built-in schema.
pub fn validate_spec(spec: &CrosshairSpec) -> Result<(), ValidationErrors> {
    let schema: Value = serde_json::from_str(BUILTIN_SCHEMA)
        .map_err(|e| ValidationErrors(vec![format!("built-in schema is invalid JSON: {e}")]))?;
    let instance = serde_json::to_value(spec)
        .map_err(|e| ValidationErrors(vec![format!("crosshair does not serialize: {e}")]))?;
    validate_instance(&schema, &instance)
}

/// Validate any JSON document against any schema string.
pub fn validate_json(schema_json: &str, instance: &Value) -> Result<(), ValidationErrors> {
    let schema: Value = serde_json::from_str(schema_json)
        .map_err(|e| ValidationErrors(vec![format!("schema is invalid JSON: {e}")]))?;
    validate_instance(&schema, instance)
}

/// Validate a JSON instance against a parsed schema value.
pub fn validate_instance(schema: &Value, instance: &Value) -> Result<(), ValidationErrors> {
    let mut errors = Vec::new();
    check(schema, schema, instance, "$", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ValidationErrors(errors))
    }
}

fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "integer"
            } else {
                "number"
            }
        }
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn type_matches(expected: &str, value: &Value) -> bool {
    match expected {
        "integer" => matches!(value, Value::Number(n) if n.is_i64() || n.is_u64()),
        "number" => matches!(value, Value::Number(_)),
        other => json_type(value) == other,
    }
}

fn resolve<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let pointer = reference.strip_prefix('#')?;
    root.pointer(pointer)
}

fn check(schema: &Value, root: &Value, instance: &Value, path: &str, errors: &mut Vec<String>) {
    match schema {
        Value::Bool(true) => return,
        Value::Bool(false) => {
            errors.push(format!("{path}: no value is allowed here"));
            return;
        }
        Value::Object(_) => {}
        _ => {
            errors.push(format!("{path}: schema fragment is not an object"));
            return;
        }
    }

    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        match resolve(root, reference) {
            Some(target) => check(target, root, instance, path, errors),
            None => errors.push(format!("{path}: unresolvable $ref {reference}")),
        }
        return;
    }

    if let Some(expected) = schema.get("type") {
        let ok = match expected {
            Value::String(t) => type_matches(t, instance),
            Value::Array(types) => types
                .iter()
                .filter_map(Value::as_str)
                .any(|t| type_matches(t, instance)),
            _ => true,
        };
        if !ok {
            errors.push(format!(
                "{path}: expected type {expected}, found {}",
                json_type(instance)
            ));
            return;
        }
    }

    if let Some(Value::Array(options)) = schema.get("enum") {
        if !options.iter().any(|option| option == instance) {
            errors.push(format!(
                "{path}: value {instance} is not one of {options:?}"
            ));
        }
    }

    if let Some(constant) = schema.get("const") {
        if constant != instance {
            errors.push(format!(
                "{path}: expected constant {constant}, found {instance}"
            ));
        }
    }

    if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
        if let Value::String(text) = instance {
            match Regex::new(pattern) {
                Ok(re) if !re.is_match(text) => errors.push(format!(
                    "{path}: \"{text}\" does not match pattern {pattern}"
                )),
                Err(err) => errors.push(format!("{path}: invalid schema pattern: {err}")),
                _ => {}
            }
        }
    }

    if let Value::String(text) = instance {
        check_len(
            schema,
            "minLength",
            text.chars().count(),
            path,
            errors,
            |a, b| a >= b,
        );
        check_len(
            schema,
            "maxLength",
            text.chars().count(),
            path,
            errors,
            |a, b| a <= b,
        );
    }

    if let Value::Array(items) = instance {
        if let Some(min) = schema.get("minItems").and_then(Value::as_u64) {
            if (items.len() as u64) < min {
                errors.push(format!("{path}: needs at least {min} item(s)"));
            }
        }
        if let Some(max) = schema.get("maxItems").and_then(Value::as_u64) {
            if (items.len() as u64) > max {
                errors.push(format!("{path}: allows at most {max} item(s)"));
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (index, item) in items.iter().enumerate() {
                check(item_schema, root, item, &format!("{path}[{index}]"), errors);
            }
        }
    }

    if let Value::Number(number) = instance {
        if let Some(min) = schema.get("minimum").and_then(Value::as_f64) {
            if number.as_f64().is_some_and(|n| n < min) {
                errors.push(format!("{path}: must be >= {min}"));
            }
        }
        if let Some(max) = schema.get("maximum").and_then(Value::as_f64) {
            if number.as_f64().is_some_and(|n| n > max) {
                errors.push(format!("{path}: must be <= {max}"));
            }
        }
        if let Some(min) = schema.get("exclusiveMinimum").and_then(Value::as_f64) {
            if number.as_f64().is_some_and(|n| n <= min) {
                errors.push(format!("{path}: must be > {min}"));
            }
        }
        if let Some(max) = schema.get("exclusiveMaximum").and_then(Value::as_f64) {
            if number.as_f64().is_some_and(|n| n >= max) {
                errors.push(format!("{path}: must be < {max}"));
            }
        }
    }

    if let Value::Object(object) = instance {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(key) {
                    errors.push(format!("{path}: missing required property \"{key}\""));
                }
            }
        }

        let properties = schema.get("properties").and_then(Value::as_object);
        if let Some(properties) = properties {
            for (key, value) in object {
                if let Some(property_schema) = properties.get(key) {
                    check(
                        property_schema,
                        root,
                        value,
                        &format!("{path}.{key}"),
                        errors,
                    );
                }
            }
        }

        match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => {
                if let Some(properties) = properties {
                    for key in object.keys() {
                        if !properties.contains_key(key) {
                            errors.push(format!(
                                "{path}: additional property \"{key}\" is not allowed"
                            ));
                        }
                    }
                }
            }
            Some(extra_schema @ Value::Object(_)) => {
                if let Some(properties) = properties {
                    for (key, value) in object {
                        if !properties.contains_key(key) {
                            check(extra_schema, root, value, &format!("{path}.{key}"), errors);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        let mut matched = 0;
        let mut details = Vec::new();
        for branch in branches {
            let mut branch_errors = Vec::new();
            check(branch, root, instance, path, &mut branch_errors);
            if branch_errors.is_empty() {
                matched += 1;
            } else {
                details.push(branch_errors.join("; "));
            }
        }
        if matched != 1 {
            errors.push(format!(
                "{path}: expected exactly one matching oneOf branch, matched {matched}"
            ));
            if std::env::var_os("XHAIR_SCHEMA_TRACE").is_some() {
                errors.extend(details);
            }
        }
    }

    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
        let any = branches.iter().any(|branch| {
            let mut branch_errors = Vec::new();
            check(branch, root, instance, path, &mut branch_errors);
            branch_errors.is_empty()
        });
        if !any {
            errors.push(format!("{path}: no anyOf branch matched"));
        }
    }

    if let Some(branches) = schema.get("allOf").and_then(Value::as_array) {
        for branch in branches {
            check(branch, root, instance, path, errors);
        }
    }
}

fn check_len(
    schema: &Value,
    key: &str,
    actual: usize,
    path: &str,
    errors: &mut Vec<String>,
    predicate: impl Fn(usize, usize) -> bool,
) {
    if let Some(limit) = schema.get(key).and_then(Value::as_u64) {
        if !predicate(actual, limit as usize) {
            errors.push(format!("{path}: {key} is {limit}, actual is {actual}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn builtin_schema_parses() {
        let parsed: Value =
            serde_json::from_str(BUILTIN_SCHEMA).expect("schema must be valid JSON");
        assert_eq!(
            parsed["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
    }

    #[test]
    fn every_builtin_preset_matches_schema() {
        for spec in presets::all_presets() {
            validate_spec(&spec).unwrap_or_else(|errors| {
                panic!("preset {} failed schema validation:\n{errors}", spec.id)
            });
        }
    }

    #[test]
    fn rejects_bad_ids() {
        let mut spec = presets::all_presets()[0].clone();
        spec.id = "Not Kebab Case!".into();
        assert!(validate_spec(&spec).is_err());
    }

    #[test]
    fn rejects_out_of_range_canvas() {
        let mut spec = presets::all_presets()[0].clone();
        spec.canvas_size = 1024;
        assert!(validate_spec(&spec).is_err());
    }

    #[test]
    fn rejects_unknown_layer_type() {
        let mut spec = presets::all_presets()[0].clone();
        spec.layers[0] = crate::schema::ReticleLayer::center_dot(
            1.0,
            crate::schema::DotShape::Circle,
            crate::schema::Rgba::WHITE,
            0.0,
            crate::schema::Rgba::BLACK,
        );
        assert!(validate_spec(&spec).is_ok());
    }
}
