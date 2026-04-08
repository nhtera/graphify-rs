//! XLSX (Excel) text extraction using the `calamine` crate.
//!
//! Reads all worksheets from an .xlsx file and converts cell data
//! into tab-separated text (one row per line, sheets separated by headers).

use calamine::{open_workbook, Data, Reader, Xlsx};
use std::path::Path;

/// Extract text content from an .xlsx file.
/// Returns tab-separated rows grouped by sheet name.
/// Returns empty string for corrupted/empty workbooks.
pub fn extract_xlsx_text(path: &Path) -> anyhow::Result<String> {
    let mut workbook: Xlsx<_> = match open_workbook(path) {
        Ok(wb) => wb,
        Err(e) => {
            tracing::warn!("Failed to open .xlsx {}: {e}", path.display());
            return Ok(String::new());
        }
    };

    let sheet_names: Vec<String> = workbook.sheet_names().to_vec();
    if sheet_names.is_empty() {
        return Ok(String::new());
    }

    let mut output = String::new();

    for name in &sheet_names {
        let range = match workbook.worksheet_range(name) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("Failed to read sheet '{name}': {e}");
                continue;
            }
        };

        if range.is_empty() {
            continue;
        }

        // Sheet header (only if multiple sheets with content).
        if sheet_names.len() > 1 {
            if !output.is_empty() {
                output.push('\n');
            }
            output.push_str(&format!("[Sheet: {name}]\n"));
        }

        for row in range.rows() {
            let cells: Vec<String> = row.iter().map(format_cell).collect();
            let line = cells.join("\t");
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if !output.is_empty() && !output.ends_with('\n') {
                    output.push('\n');
                }
                output.push_str(trimmed);
                output.push('\n');
            }
        }
    }

    Ok(output.trim_end().to_string())
}

/// Format a single cell value to a string.
fn format_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => format_float(*f),
        Data::Bool(b) => b.to_string(),
        Data::Error(e) => format!("#ERR:{e:?}"),
        Data::DateTime(dt) => format!("{dt}"),
        Data::DateTimeIso(s) => s.clone(),
        Data::DurationIso(s) => s.clone(),
    }
}

/// Format a float — drop trailing `.0` for integers stored as floats.
fn format_float(f: f64) -> String {
    if f == f.trunc() && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_cell_types() {
        assert_eq!(format_cell(&Data::Empty), "");
        assert_eq!(format_cell(&Data::String("hello".into())), "hello");
        assert_eq!(format_cell(&Data::Int(42)), "42");
        assert_eq!(format_cell(&Data::Bool(true)), "true");
    }

    #[test]
    fn test_format_float_integer() {
        assert_eq!(format_float(42.0), "42");
        assert_eq!(format_float(3.14), "3.14");
        assert_eq!(format_float(-100.0), "-100");
    }

    #[test]
    fn test_nonexistent_file_returns_empty() {
        // calamine's open_workbook wraps the IO error internally;
        // our function catches it and returns empty string.
        let result = extract_xlsx_text(Path::new("/nonexistent/file.xlsx")).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_invalid_xlsx_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.xlsx");
        std::fs::write(&path, b"not an xlsx file").unwrap();
        let result = extract_xlsx_text(&path).unwrap();
        assert!(result.is_empty());
    }
}
