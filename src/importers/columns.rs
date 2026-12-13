//! CSV header matching shared by the CSV-based importers and exporters.

use csv::StringRecord;

/// Resolves column names in a CSV header row. Matching ignores case,
/// whitespace, and punctuation, so `Login URI`, `login_uri`, and `loginURI`
/// all refer to the same column.
pub(crate) struct ColumnIndex {
    headers: Vec<String>,
}

impl ColumnIndex {
    pub(crate) fn new(headers: &StringRecord) -> Self {
        Self {
            headers: headers.iter().map(normalize).collect(),
        }
    }

    /// Index of the first column matching any of `names`.
    pub(crate) fn position(&self, names: &[&str]) -> Option<usize> {
        self.headers
            .iter()
            .position(|header| names.iter().any(|name| header == &normalize(name)))
    }

    /// Value of the first column matching any of `names`.
    pub(crate) fn value<'a>(&self, row: &'a StringRecord, names: &[&str]) -> &'a str {
        self.position(names)
            .and_then(|index| row.get(index))
            .unwrap_or_default()
    }
}

fn normalize(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
