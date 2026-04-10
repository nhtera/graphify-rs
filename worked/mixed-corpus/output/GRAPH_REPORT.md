# Knowledge Graph Report

## Summary

- **Nodes:** 55
- **Edges:** 46
- **Communities:** 21

## God Nodes

- **Pipeline Architecture** — 5 edges, score 0.68 (community 3)
- **Stage** — 4 edges, score 0.54 (community 8)
- **Data Processing Service** — 4 edges, score 0.38 (community 7)
- **Error Isolation** — 3 edges, score 0.34 (community 2)
- **Continue-on-Error Flag** — 3 edges, score 0.32 (community 2)
- **POST /api/records** — 3 edges, score 0.31 (community 13)
- **PipelineError** — 3 edges, score 0.29 (community 4)
- **Pipeline Configuration** — 2 edges, score 0.20 (community 10)
- **Data Record** — 2 edges, score 0.20 (community 15)
- **Rate Limiting** — 2 edges, score 0.19 (community 14)

## Communities

### Community 0 — Code: Processor, add_transform, add_validator

- **Size:** 7 nodes
- **Cohesion:** 0.29
- **Top nodes:** processor_rs_processor, processor_rs_processor_add_transform, processor_rs_processor_add_validator, processor_rs_processor_new, processor_rs_processor_process_batch, processor_rs_processor_transform, processor_rs_processor_validate

### Community 1 — Code: Pipeline, add_stage, error_log

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** pipeline_rs_pipeline, pipeline_rs_pipeline_add_stage, pipeline_rs_pipeline_error_log, pipeline_rs_pipeline_execute, pipeline_rs_pipeline_new

### Community 2 — Code: Continue-on-Error Flag, Error Isolation, Enrichment Stage

- **Size:** 4 nodes
- **Cohesion:** 0.67
- **Top nodes:** continue_on_error_flag, error_isolation, enrichment_stage, validation_stage

### Community 3 — Document: Pipeline Architecture, Batch Processing, Composability

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** pipeline_architecture, batch_processing, composability, testability

### Community 4 — Code: PipelineError, Post-processing Error Reports, Real-time Monitoring Dashboard

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** pipeline_error, error_reports, monitoring_dashboard, retry_logic

### Community 5 — Code: pipeline.rs, default_pipeline, PipelineError

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** pipeline_rs, pipeline_rs_default_pipeline, pipeline_rs_pipelineerror

### Community 6 — Code: processor.rs, Record, NOTE: Data processor — reads, validates, and transforms input records

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** processor_rs, processor_rs_record, processor_rs_rationale_l1

### Community 7 — Document: Data Processing Service, Error Handling, REST API

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** data_processing_service, error_handling, rest_api

### Community 8 — Document: Stage, Parallel Stage Execution, Record as HashMap<String, Value>

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** stage, parallel_stage_execution, record_hashmap

### Community 9 — Code: Bearer Token, Auth Service

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** bearer_token, auth_service

### Community 10 — Document: Pipeline Configuration, GET /api/pipelines

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** pipeline, get_api_pipelines

### Community 11 — Code: PipelineResult, failed

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** pipeline_rs_pipelineresult, pipeline_rs_pipelineresult_failed

### Community 12 — Rationale: Stage, NOTE: Pipeline orchestrator — chains multiple processors with error handling

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** pipeline_rs_stage, pipeline_rs_rationale_l1

### Community 13 — Document: POST /api/records, Batch Record Submission

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** post_api_records, batch_submission

### Community 14 — Document: Rate Limiting, API Key

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** rate_limit, api_key

### Community 15 — Document: Data Record, GET /api/records/:id

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** record, get_api_records_id

### Community 16 — Document: api_spec.md

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_spec_md

### Community 17 — Document: Checkpoint/Resume

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** checkpoint_resume

### Community 18 — Document: design_notes.md

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** design_notes_md

### Community 19 — Code: GET /api/health

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** get_api_health

### Community 20 — Document: Streaming Mode

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** streaming_mode

## Surprising Connections

- **parallel_stage_execution** → **stage** — ConceptuallyRelatedTo (Inferred, confidence 85%, surprise 33%)
- **record_hashmap** → **stage** — DependsOn (Inferred, confidence 85%, surprise 33%)
- **enrichment_stage** → **error_isolation** — RationaleFor (Inferred, confidence 80%, surprise 30%)
- **validation_stage** → **error_isolation** — RationaleFor (Inferred, confidence 85%, surprise 28%)
- **batch_processing** → **pipeline_architecture** — ConceptuallyRelatedTo (Inferred, confidence 80%, surprise 17%)

## Ambiguous Edges

_No ambiguous edges found._

## Gaps & Issues

### Isolated Nodes (degree ≤ 1)

- api_key
- api_spec_md
- auth_service
- batch_processing
- batch_submission
- checkpoint_resume
- composability
- design_notes_md
- error_handling
- error_reports
- get_api_health
- get_api_pipelines
- get_api_records_id
- monitoring_dashboard
- parallel_stage_execution
- pipeline_rs_default_pipeline
- pipeline_rs_pipeline_add_stage
- pipeline_rs_pipeline_error_log
- pipeline_rs_pipeline_execute
- pipeline_rs_pipeline_new
- pipeline_rs_pipelineerror
- pipeline_rs_pipelineresult_failed
- pipeline_rs_rationale_l1
- processor_rs_processor_add_transform
- processor_rs_processor_add_validator
- processor_rs_processor_new
- processor_rs_processor_process_batch
- processor_rs_processor_transform
- processor_rs_processor_validate
- processor_rs_rationale_l1
- record_hashmap
- rest_api
- retry_logic
- streaming_mode
- testability

### Thin Communities (< 3 nodes)

- Community 9
- Community 10
- Community 11
- Community 12
- Community 13
- Community 14
- Community 15
- Community 16
- Community 17
- Community 18
- Community 19
- Community 20

## Hyperedges

- **error_isolation** ← enrichment_stage, pipeline_architecture, validation_stage [RationaleFor]

## Suggested Questions

1. What role does `Pipeline Architecture` play across the codebase? (5 connections)
2. How do community 0 (Code: Processor, add_transform, add_validator) and community 1 (Code: Pipeline, add_stage, error_log) interact?
3. Why is `parallel_stage_execution` connected to `stage`? (ConceptuallyRelatedTo, confidence 85%)
4. What are the isolated components and should they be connected?
5. Trace the dependency chain from `Pipeline Architecture` to `Stage`
6. Verify: are the inferred connections to `Stage` accurate?
7. How does `Data Record` bridge communities 13, 15?

