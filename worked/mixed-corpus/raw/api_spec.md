# API Specification: Data Processing Service

## Overview

REST API for submitting, processing, and retrieving data records through configurable pipelines.

## Endpoints

### POST /api/records
Submit a batch of records for processing.

**Request:**
```json
{
  "pipeline": "default",
  "records": [
    {"id": "r1", "fields": {"name": "Alice", "score": 95.5}},
    {"id": "r2", "fields": {"name": "Bob", "score": 87.0}}
  ]
}
```

**Response (200):**
```json
{
  "status": "complete",
  "records_in": 2,
  "records_out": 2,
  "errors": 0
}
```

### GET /api/records/:id
Retrieve a processed record by ID.

### GET /api/pipelines
List available pipeline configurations.

### GET /api/health
Health check endpoint.

## Error Handling

| Status | Meaning |
|--------|---------|
| 200 | Success |
| 400 | Invalid request body |
| 404 | Record or pipeline not found |
| 422 | Validation failed (see errors array) |
| 500 | Internal processing error |

## Authentication

All endpoints require a Bearer token in the Authorization header. Tokens are issued by the auth service and expire after 1 hour.

## Rate Limits

- 100 requests per minute per API key
- Maximum batch size: 1000 records
- Maximum record size: 64KB
