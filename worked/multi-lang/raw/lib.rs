// NOTE: Core processing library — shared validation and transform logic
use std::collections::HashMap;

/// Validates and normalizes input data before processing.
pub struct Validator {
    rules: HashMap<String, ValidationRule>,
}

pub enum ValidationRule {
    Required,
    MaxLength(usize),
    Pattern(String),
}

impl Validator {
    pub fn new() -> Self {
        Validator {
            rules: HashMap::new(),
        }
    }

    pub fn add_rule(&mut self, field: &str, rule: ValidationRule) {
        self.rules.insert(field.to_string(), rule);
    }

    pub fn validate(&self, data: &HashMap<String, String>) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for (field, rule) in &self.rules {
            match rule {
                ValidationRule::Required => {
                    if !data.contains_key(field) {
                        errors.push(format!("{field} is required"));
                    }
                }
                ValidationRule::MaxLength(max) => {
                    if let Some(val) = data.get(field) {
                        if val.len() > *max {
                            errors.push(format!("{field} exceeds max length {max}"));
                        }
                    }
                }
                ValidationRule::Pattern(_pat) => {}
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

/// Transforms raw data into normalized output format.
pub fn normalize(input: &str) -> String {
    input.trim().to_lowercase()
}

pub fn hash_value(input: &str) -> u64 {
    input.bytes().fold(0u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64))
}
