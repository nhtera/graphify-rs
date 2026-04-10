// NOTE: Pipeline orchestrator — chains multiple processors with error handling
use crate::processor::{Processor, Record};

/// Pipeline stage with a name and processor instance.
pub struct Stage {
    pub name: String,
    pub processor: Processor,
    pub continue_on_error: bool,
}

/// Orchestrates a sequence of processing stages.
pub struct Pipeline {
    stages: Vec<Stage>,
    error_log: Vec<PipelineError>,
}

#[derive(Debug)]
pub struct PipelineError {
    pub stage: String,
    pub message: String,
    pub record_count: usize,
}

impl Pipeline {
    pub fn new() -> Self {
        Pipeline {
            stages: Vec::new(),
            error_log: Vec::new(),
        }
    }

    pub fn add_stage(&mut self, stage: Stage) {
        self.stages.push(stage);
    }

    /// Execute all stages in order on the given records.
    pub fn execute(&mut self, records: &mut Vec<Record>) -> PipelineResult {
        let initial_count = records.len();
        let mut total_errors = 0;

        for stage in &self.stages {
            let (success, errors) = stage.processor.process_batch(records);
            if !errors.is_empty() {
                total_errors += errors.len();
                self.error_log.push(PipelineError {
                    stage: stage.name.clone(),
                    message: errors.join("; "),
                    record_count: errors.len(),
                });
                if !stage.continue_on_error {
                    return PipelineResult::failed(&stage.name, total_errors);
                }
            }
        }

        PipelineResult {
            status: PipelineStatus::Complete,
            records_in: initial_count,
            records_out: records.len(),
            errors: total_errors,
        }
    }

    pub fn error_log(&self) -> &[PipelineError] {
        &self.error_log
    }
}

pub struct PipelineResult {
    pub status: PipelineStatus,
    pub records_in: usize,
    pub records_out: usize,
    pub errors: usize,
}

pub enum PipelineStatus {
    Complete,
    Failed(String),
}

impl PipelineResult {
    fn failed(stage: &str, errors: usize) -> Self {
        PipelineResult {
            status: PipelineStatus::Failed(stage.to_string()),
            records_in: 0,
            records_out: 0,
            errors,
        }
    }
}

/// Create a default three-stage pipeline: validate → normalize → enrich.
pub fn default_pipeline() -> Pipeline {
    let mut pipeline = Pipeline::new();
    pipeline.add_stage(Stage {
        name: "validate".to_string(),
        processor: Processor::new(),
        continue_on_error: false,
    });
    pipeline.add_stage(Stage {
        name: "normalize".to_string(),
        processor: Processor::new(),
        continue_on_error: true,
    });
    pipeline.add_stage(Stage {
        name: "enrich".to_string(),
        processor: Processor::new(),
        continue_on_error: true,
    });
    pipeline
}
