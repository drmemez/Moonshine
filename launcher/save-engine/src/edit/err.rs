//! Why a change was refused: a short code the page knows (`item_limit`,
//! `no_free_spot`, …) and a sentence for the player.

use std::fmt;

#[derive(Debug, Clone, serde::Serialize)]
pub struct EditError {
    pub code: String,
    pub detail: String,
    pub part: Option<String>,
    pub field: Option<String>,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() || self.detail == self.code {
            f.write_str(&self.code)
        } else {
            write!(f, "{}: {}", self.code, self.detail)
        }
    }
}

impl std::error::Error for EditError {}

impl EditError {
    pub fn new(code: &str) -> Self {
        Self { code: code.into(), detail: code.into(), part: None, field: None }
    }

    pub fn detail(code: &str, detail: impl Into<String>) -> Self {
        Self { code: code.into(), detail: detail.into(), part: None, field: None }
    }

    pub fn part(mut self, part: &str) -> Self {
        self.part = Some(part.into());
        self
    }

    pub fn field(mut self, field: &str) -> Self {
        self.field = Some(field.into());
        self
    }
}

/// The save is laid out differently from what Moonshine knows.
pub fn layout(detail: impl Into<String>) -> EditError {
    EditError::detail("layout_changed", detail)
}

/// A refusal with only a code.
pub fn code(code: &str) -> EditError {
    EditError::new(code)
}

/// The EditError inside an error, or one made from its message.
pub fn of(e: &anyhow::Error) -> EditError {
    if let Some(x) = e.downcast_ref::<EditError>() {
        return x.clone();
    }
    let text = e.to_string();
    let code = text.split(':').next().unwrap_or("error").trim();
    let code = if code.is_empty() || code.contains(' ') { "error" } else { code };
    EditError::detail(code, text.chars().take(400).collect::<String>())
}
