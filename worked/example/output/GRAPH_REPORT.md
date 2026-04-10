# Knowledge Graph Report

## Summary

- **Nodes:** 111
- **Edges:** 126
- **Communities:** 43

## God Nodes

- **Cross-Reference Detection** — 6 edges, score 0.28 (community 2)
- **Storage Module** — 6 edges, score 0.22 (community 1)
- **Parsing Stage** — 5 edges, score 0.20 (community 6)
- **Parser (parser.py)** — 4 edges, score 0.18 (community 1)
- **find_cross_references function** — 3 edges, score 0.18 (community 5)
- **Keyword Extraction** — 4 edges, score 0.17 (community 9)
- **validate_document function** — 3 edges, score 0.16 (community 3)
- **parse_and_save** — 3 edges, score 0.15 (community 3)
- **save_parsed function** — 3 edges, score 0.15 (community 3)
- **API Layer (api.py)** — 4 edges, score 0.15 (community 1)

## Communities

### Community 0 — Code: storage.py, Flat JSON Index, load_index function

- **Size:** 7 nodes
- **Cohesion:** 0.29
- **Top nodes:** storage_py, flat_json_index, load_index, delete_record, list_records, load_record, storage_py__ensure_storage

### Community 1 — Code: Storage Module, API Layer (api.py), Document Pipeline

- **Size:** 7 nodes
- **Cohesion:** 0.57
- **Top nodes:** storage, api_layer, document_pipeline, parser, processor, validator, repository_pattern

### Community 2 — Document: Cross-Reference Detection, Cross-Reference Graph, Embedding Similarity

- **Size:** 5 nodes
- **Cohesion:** 0.40
- **Top nodes:** cross_reference_detection, cross_reference_graph, embedding_similarity, keyword_overlap_threshold, tfidf

### Community 3 — Code: parser.py, parse_and_save, save_parsed function

- **Size:** 5 nodes
- **Cohesion:** 0.50
- **Top nodes:** parser_py, parse_and_save, save_parsed, validate_document, parse_file

### Community 4 — Code: api.py, handle_delete, Delete a document by ID.

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** api_py, api_py_handle_delete, api_py_handle_delete_docstring, http_api

### Community 5 — Code: processor.py, enrich_document function, find_cross_references function

- **Size:** 4 nodes
- **Cohesion:** 0.83
- **Top nodes:** processor_py, enrich_document, find_cross_references, extract_keywords

### Community 6 — Document: Parsing Stage, JSON Format, Markdown Format

- **Size:** 4 nodes
- **Cohesion:** 0.50
- **Top nodes:** parsing_stage, json_format, markdown_format, plaintext_format

### Community 7 — Code: save_processed function, Flat File Storage, SQLite

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** save_processed, flat_file_storage, sqlite

### Community 8 — Document: Embedding-Based Similarity, Nearest-Neighbor Search, Sentence Transformer

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** embedding_based_similarity, nearest_neighbor_search, sentence_transformer

### Community 9 — Document: Keyword Extraction, Stopword Stripping, TF-IDF

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** keyword_extraction, stopword_stripping, tf_idf

### Community 10 — Code: Processing Stage, Validation Stage, Storage Stage

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** processing_stage, validation_stage, storage_stage

### Community 11 — Code: validator.py, normalize_text function, ValidationError

- **Size:** 3 nodes
- **Cohesion:** 0.67
- **Top nodes:** validator_py, normalize_text, validator_py_validationerror

### Community 12 — Code: handle_enrich, Re-enrich a document to pick up new cross-references.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_py_handle_enrich, api_py_handle_enrich_docstring

### Community 13 — Rationale: handle_get, Fetch a document by ID and return it.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_py_handle_get, api_py_handle_get_docstring

### Community 14 — Rationale: handle_list, List all document IDs in storage.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_py_handle_list, api_py_handle_list_docstring

### Community 15 — Rationale: handle_search, Simple keyword search over the index.
    Returns documents whose keyword list overlaps with the query terms.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_py_handle_search, api_py_handle_search_docstring

### Community 16 — Code: handle_upload, Accept a list of file paths, run the full pipeline on each,
    and return a summary of what succeeded and what failed.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** api_py_handle_upload, api_py_handle_upload_docstring

### Community 17 — Rationale: batch_parse, Parse a list of files and return their record IDs.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_batch_parse, parser_py_batch_parse_docstring

### Community 18 — Code: parse_and_save, Full pipeline: parse, validate, save. Returns the saved record ID.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_parse_and_save, parser_py_parse_and_save_docstring

### Community 19 — Rationale: parse_file, Read a file from disk and return a structured document.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_parse_file, parser_py_parse_file_docstring

### Community 20 — Rationale: parse_json, Parse a JSON document into a structured dict.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_parse_json, parser_py_parse_json_docstring

### Community 21 — Code: parse_markdown, Extract title, sections, and links from markdown.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_parse_markdown, parser_py_parse_markdown_docstring

### Community 22 — Code: parse_plaintext, Split plaintext into paragraphs.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** parser_py_parse_plaintext, parser_py_parse_plaintext_docstring

### Community 23 — Code: enrich_document, Add keyword index and cross-references to a validated document.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_enrich_document, processor_py_enrich_document_docstring

### Community 24 — Rationale: extract_keywords, Pull non-stopword tokens from text, deduplicated.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_extract_keywords, processor_py_extract_keywords_docstring

### Community 25 — Rationale: find_cross_references, Look up the index and return IDs of related documents by keyword overlap.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_find_cross_references, processor_py_find_cross_references_docstring

### Community 26 — Rationale: normalize_text, Lowercase, strip extra whitespace, remove control characters.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_normalize_text, processor_py_normalize_text_docstring

### Community 27 — Rationale: process_and_save, Enrich a validated document and persist it. Returns the record ID.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_process_and_save, processor_py_process_and_save_docstring

### Community 28 — Rationale: reprocess_all, Re-enrich all records in the index. Returns count of records updated.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** processor_py_reprocess_all, processor_py_reprocess_all_docstring

### Community 29 — Rationale: delete_record, Remove a document and its index entry. Returns True if it existed.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_delete_record, storage_py_delete_record_docstring

### Community 30 — Code: list_records, Return all record IDs currently in storage.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_list_records, storage_py_list_records_docstring

### Community 31 — Code: load_index, Load the full document index from disk.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_load_index, storage_py_load_index_docstring

### Community 32 — Code: load_record, Fetch a single document by ID.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_load_record, storage_py_load_record_docstring

### Community 33 — Rationale: save_index, Persist the index to disk.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_save_index, storage_py_save_index_docstring

### Community 34 — Rationale: save_parsed, Write a parsed document to storage. Returns the assigned record ID.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_save_parsed, storage_py_save_parsed_docstring

### Community 35 — Rationale: save_processed, Write an enriched document to storage, updating the index with keywords.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** storage_py_save_processed, storage_py_save_processed_docstring

### Community 36 — Rationale: check_format, Raise if the format is not in the allowed list.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** validator_py_check_format, validator_py_check_format_docstring

### Community 37 — Code: check_required_fields, Raise if any required field is missing.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** validator_py_check_required_fields, validator_py_check_required_fields_docstring

### Community 38 — Code: normalize_fields, Clean up text fields using the processor.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** validator_py_normalize_fields, validator_py_normalize_fields_docstring

### Community 39 — Code: validate_batch, Validate a list of documents. Returns (valid_docs, errors).

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** validator_py_validate_batch, validator_py_validate_batch_docstring

### Community 40 — Code: validate_document, Run all validation checks on a parsed document. Raises ValidationError on failure.

- **Size:** 2 nodes
- **Cohesion:** 1.00
- **Top nodes:** validator_py_validate_document, validator_py_validate_document_docstring

### Community 41 — Document: architecture.md

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** architecture_md

### Community 42 — Document: notes.md

- **Size:** 1 nodes
- **Cohesion:** 1.00
- **Top nodes:** notes_md

## Surprising Connections

- **repository_pattern** → **storage** — RationaleFor (Inferred, confidence 85%, surprise 31%)
- **api_py** → **storage_py** — DependsOn (Inferred, confidence 85%, surprise 30%)
- **api_py** → **processor_py** — DependsOn (Inferred, confidence 85%, surprise 30%)
- **api_py** → **validator_py** — DependsOn (Inferred, confidence 85%, surprise 29%)
- **api_py** → **parser_py** — DependsOn (Inferred, confidence 85%, surprise 29%)

## Ambiguous Edges

_No ambiguous edges found._

## Gaps & Issues

### Isolated Nodes (degree ≤ 1)

- api_py_handle_delete_docstring
- api_py_handle_enrich_docstring
- api_py_handle_get_docstring
- api_py_handle_list_docstring
- api_py_handle_search_docstring
- api_py_handle_upload_docstring
- architecture_md
- cross_reference_graph
- delete_record
- embedding_similarity
- http_api
- json_format
- keyword_overlap_threshold
- list_records
- load_record
- markdown_format
- nearest_neighbor_search
- notes_md
- parse_file
- parser_py_batch_parse_docstring
- parser_py_parse_and_save_docstring
- parser_py_parse_file_docstring
- parser_py_parse_json_docstring
- parser_py_parse_markdown_docstring
- parser_py_parse_plaintext_docstring
- plaintext_format
- processor_py_enrich_document_docstring
- processor_py_extract_keywords_docstring
- processor_py_find_cross_references_docstring
- processor_py_normalize_text_docstring
- processor_py_process_and_save_docstring
- processor_py_reprocess_all_docstring
- repository_pattern
- sentence_transformer
- stopword_stripping
- storage_py__ensure_storage
- storage_py_delete_record_docstring
- storage_py_list_records_docstring
- storage_py_load_index_docstring
- storage_py_load_record_docstring
- storage_py_save_index_docstring
- storage_py_save_parsed_docstring
- storage_py_save_processed_docstring
- tf_idf
- tfidf
- validator_py_check_format_docstring
- validator_py_check_required_fields_docstring
- validator_py_normalize_fields_docstring
- validator_py_validate_batch_docstring
- validator_py_validate_document_docstring
- validator_py_validationerror

### Thin Communities (< 3 nodes)

- Community 12
- Community 13
- Community 14
- Community 15
- Community 16
- Community 17
- Community 18
- Community 19
- Community 20
- Community 21
- Community 22
- Community 23
- Community 24
- Community 25
- Community 26
- Community 27
- Community 28
- Community 29
- Community 30
- Community 31
- Community 32
- Community 33
- Community 34
- Community 35
- Community 36
- Community 37
- Community 38
- Community 39
- Community 40
- Community 41
- Community 42

## Hyperedges

- **storage** ← api_layer, document_pipeline, parser, processor, validator [DependsOn]

## Suggested Questions

1. What role does `Cross-Reference Detection` play across the codebase? (6 connections)
2. How do community 0 (Code: storage.py, Flat JSON Index, load_index function) and community 1 (Code: Storage Module, API Layer (api.py), Document Pipeline) interact?
3. Why is `repository_pattern` connected to `storage`? (RationaleFor, confidence 85%)
4. What are the isolated components and should they be connected?
5. Trace the dependency chain from `Cross-Reference Detection` to `Storage Module`
6. Verify: are the inferred connections to `Storage Module` accurate?
7. How does `Cross-Reference Detection` bridge communities 5, 2, 9?

