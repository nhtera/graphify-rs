# Design Notes: Data Processing Pipeline

## Motivation

The pipeline architecture separates concerns into independent stages, each responsible for a single transformation. This enables:

1. **Composability** — Add or remove stages without modifying existing code
2. **Error isolation** — A failing validation stage does not corrupt downstream transforms
3. **Testability** — Each stage can be unit-tested in isolation

## Architecture Decisions

### Record as a HashMap
We chose `HashMap<String, Value>` over strongly-typed structs because:
- Input schemas vary across data sources
- Processors need to handle unknown fields gracefully
- Validation rules are defined at runtime, not compile time

### Continue-on-Error Flag
Each `Stage` has a `continue_on_error` flag:
- **Validation stages**: `false` — stop pipeline on invalid data
- **Enrichment stages**: `true` — skip failed records, process the rest

### Error Logging
`PipelineError` captures stage name, message, and affected record count. This powers:
- Real-time monitoring dashboards
- Post-processing error reports
- Retry logic for transient failures

## Performance Considerations

- Batch processing amortizes per-record overhead
- Validators run sequentially (first-failure-wins) to minimize unnecessary checks
- Transforms mutate records in place to avoid allocation

## Future Work

- Parallel stage execution for independent transforms
- Streaming mode for unbounded input
- Checkpoint/resume for long-running pipelines
