# Review: Mixed Corpus Graph

## Graph Statistics

| Metric | Value |
|--------|-------|
| Nodes | 55 |
| Edges | 46 |
| Communities | 21 |
| Modularity (Q) | 0.679 |
| LLM extractions | 2 (design_notes.md, api_spec.md) |
| Hyperedges | 1 |

## God Nodes

| Node | Type | Edges | Score | Community |
|------|------|-------|-------|-----------|
| Pipeline Architecture | Document | 5 | 0.68 | 3 |
| Stage | Document | 4 | 0.54 | 8 |
| Data Processing Service | Document | 4 | 0.38 | 7 |
| Error Isolation | Code | 3 | 0.34 | 2 |
| Continue-on-Error Flag | Code | 3 | 0.32 | 2 |

**Key insight:** The top god nodes are all document-extracted concepts, not code symbols. This is because the design docs describe high-level architecture that connects multiple code components, making them natural hubs.

## Hyperedge

```
error_isolation ← enrichment_stage, pipeline_architecture, validation_stage [RationaleFor]
```

This hyperedge captures the design decision that error isolation is the rationale behind both the validation and enrichment stage designs, as well as the overall pipeline architecture. It's a genuine multi-way relationship that a simple edge can't represent.

## Surprising Connections

| Source | Target | Edge | Confidence | Surprise |
|--------|--------|------|------------|----------|
| parallel_stage_execution | stage | ConceptuallyRelatedTo | 85% | 33% |
| record_hashmap | stage | DependsOn | 85% | 33% |
| enrichment_stage | error_isolation | RationaleFor | 80% | 30% |
| validation_stage | error_isolation | RationaleFor | 85% | 28% |
| batch_processing | pipeline_architecture | ConceptuallyRelatedTo | 80% | 17% |

The LLM correctly identified that the "Record as HashMap" design decision depends on the Stage concept, and that both validation and enrichment stages exist because of the error isolation principle. These are accurate semantic extractions.

## Community Analysis

Communities split into two clear groups:

**Code communities (0, 1, 5, 6, 11, 12):**
- Processor and its 7 methods (community 0)
- Pipeline and its 5 methods (community 1)
- File-level nodes (5, 6)
- PipelineResult (11), Stage rationale (12)

**Document communities (2, 3, 4, 7, 8, 9, 10, 13, 14, 15, 16-20):**
- Error handling concepts (2): continue_on_error_flag, error_isolation
- Architecture concepts (3): pipeline_architecture, composability, testability
- Error reporting (4): PipelineError, monitoring_dashboard, retry_logic
- API concepts (7, 13, 14, 15): REST API, endpoints, rate limits

**Observation:** The high community count (21) for only 55 nodes indicates fragmentation. Many document-extracted concepts form tiny 1-2 node communities. With more raw files, these would consolidate into larger, more meaningful clusters.

## Edge Quality

- AST edges (18): all Extracted, correctly linking structs to methods
- LLM edges (28): Inferred at 80-85% confidence — semantically accurate
- No ambiguous edges — LLM confidence was high throughout
- 1 hyperedge — genuine multi-way relationship (error_isolation rationale)

## Gaps

- 34 isolated nodes — methods with single Contains edge
- 12 thin communities (< 3 nodes) — fragmentation from small corpus size
- Code→doc connections rely entirely on LLM; no explicit cross-references

## Verdict

**Quality: Good** — This example demonstrates the full power of graphify-rs: combining AST structural analysis with LLM semantic extraction to bridge code and documentation. The hyperedge detection is a standout feature. The main limitation is corpus size — with more files, the document concepts would connect more richly to code symbols. For a 4-file corpus, the 55-node, 46-edge graph provides genuine insight into the relationship between design decisions and implementation.
