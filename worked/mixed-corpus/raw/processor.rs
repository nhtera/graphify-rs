// NOTE: Data processor — reads, validates, and transforms input records
use std::collections::HashMap;

/// Represents a single data record with typed fields.
#[derive(Debug, Clone)]
pub struct Record {
    pub id: String,
    pub fields: HashMap<String, Value>,
    pub timestamp: u64,
}

#[derive(Debug, Clone)]
pub enum Value {
    Text(String),
    Number(f64),
    Boolean(bool),
    Null,
}

/// Processes raw records through validation and transformation stages.
pub struct Processor {
    validators: Vec<Box<dyn Fn(&Record) -> Result<(), String>>>,
    transforms: Vec<Box<dyn Fn(&mut Record)>>,
}

impl Processor {
    pub fn new() -> Self {
        Processor {
            validators: Vec::new(),
            transforms: Vec::new(),
        }
    }

    pub fn add_validator(&mut self, f: Box<dyn Fn(&Record) -> Result<(), String>>) {
        self.validators.push(f);
    }

    pub fn add_transform(&mut self, f: Box<dyn Fn(&mut Record)>) {
        self.transforms.push(f);
    }

    /// Run all validators on a record. Returns first error or Ok.
    pub fn validate(&self, record: &Record) -> Result<(), String> {
        for validator in &self.validators {
            validator(record)?;
        }
        Ok(())
    }

    /// Apply all transforms to a record in order.
    pub fn transform(&self, record: &mut Record) {
        for transform in &self.transforms {
            transform(record);
        }
    }

    /// Validate then transform a batch of records. Returns (successes, errors).
    pub fn process_batch(&self, records: &mut [Record]) -> (usize, Vec<String>) {
        let mut errors = Vec::new();
        let mut success_count = 0;
        for record in records.iter_mut() {
            match self.validate(record) {
                Ok(()) => {
                    self.transform(record);
                    success_count += 1;
                }
                Err(e) => errors.push(format!("Record {}: {}", record.id, e)),
            }
        }
        (success_count, errors)
    }
}
