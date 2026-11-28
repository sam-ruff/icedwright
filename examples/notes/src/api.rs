//! The notes server: its types, the [`NotesApi`] trait every call goes through, the reqwest
//! implementation and the named tasks the app starts.

use iced::futures::FutureExt;
use iced::futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

// --8<-- [start:task-names]
icedwright_probe::task_name! {
    pub ListNotes: Result<Vec<Summary>, ApiError>;
    pub OpenNote: Result<Note, ApiError>;
    pub SaveNote: Result<Note, ApiError>;
}
// --8<-- [end:task-names]

/// A note as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub title: String,
}

impl Summary {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
        }
    }
}

/// The name the beyond.md samples use for [`Summary`].
pub type NoteSummary = Summary;

/// A whole note. The body is Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    /// When the server last saved it, as the server writes it.
    #[serde(default)]
    pub updated_at: String,
}

impl Note {
    pub fn new(id: impl Into<String>, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: body.into(),
            updated_at: String::new(),
        }
    }

    /// A note the server has just saved with this title, as a test answers `SaveNote`.
    pub fn saved(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            updated_at: "just now".to_owned(),
            ..Self::default()
        }
    }

    pub fn summary(&self) -> Summary {
        Summary::new(self.id.clone(), self.title.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error("the server cannot be reached")]
    Offline,
    #[error("there is no such note")]
    NotFound,
    #[error("the server answered {0}")]
    Server(u16),
    #[error("the server's answer could not be read: {0}")]
    Decode(String),
}

// --8<-- [start:api-trait]
/// Every call the app makes to the server. Each returns a future that owns what it needs, so
/// the app can wrap it in a named task.
#[cfg_attr(test, mockall::automock)]
pub trait NotesApi: Send + Sync {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Summary>, ApiError>>;
    fn open(&self, id: String) -> BoxFuture<'static, Result<Note, ApiError>>;
    fn save(&self, note: Note) -> BoxFuture<'static, Result<Note, ApiError>>;
}
// --8<-- [end:api-trait]

/// The server over HTTP.
#[derive(Debug, Clone)]
pub struct HttpNotesApi {
    client: reqwest::Client,
    base_url: String,
}

impl HttpNotesApi {
    pub fn new(client: reqwest::Client, base_url: impl Into<String>) -> Self {
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_owned(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url)
    }
}

fn request_error(error: &reqwest::Error) -> ApiError {
    if let Some(status) = error.status() {
        return status_error(status.as_u16());
    }
    if error.is_decode() {
        return ApiError::Decode(error.to_string());
    }
    ApiError::Offline
}

fn status_error(status: u16) -> ApiError {
    match status {
        404 => ApiError::NotFound,
        other => ApiError::Server(other),
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(
    sent: Result<reqwest::Response, reqwest::Error>,
) -> Result<T, ApiError> {
    let response = sent.map_err(|error| request_error(&error))?;
    let status = response.status();
    if !status.is_success() {
        return Err(status_error(status.as_u16()));
    }
    response
        .json::<T>()
        .await
        .map_err(|error| ApiError::Decode(error.to_string()))
}

impl NotesApi for HttpNotesApi {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Summary>, ApiError>> {
        let request = self.client.get(self.url("notes"));
        async move { read_json(request.send().await).await }.boxed()
    }

    fn open(&self, id: String) -> BoxFuture<'static, Result<Note, ApiError>> {
        let request = self.client.get(self.url(&format!("notes/{id}")));
        async move { read_json(request.send().await).await }.boxed()
    }

    fn save(&self, note: Note) -> BoxFuture<'static, Result<Note, ApiError>> {
        let request = self
            .client
            .put(self.url(&format!("notes/{}", note.id)))
            .json(&note);
        async move { read_json(request.send().await).await }.boxed()
    }
}

#[cfg(test)]
mod tests {
    use icedwright_probe::TaskName;

    use super::*;

    #[test]
    fn task_names_are_the_module_paths() {
        assert_eq!(ListNotes::NAME, "notes::api::ListNotes");
        assert_eq!(OpenNote::NAME, "notes::api::OpenNote");
        assert_eq!(SaveNote::NAME, "notes::api::SaveNote");
    }

    #[test]
    fn a_missing_note_is_not_found_and_other_statuses_are_kept() {
        assert_eq!(status_error(404), ApiError::NotFound);
        assert_eq!(status_error(503), ApiError::Server(503));
    }

    #[test]
    fn the_base_url_loses_its_trailing_slash() {
        let api = HttpNotesApi::new(reqwest::Client::new(), "http://notes.test/");
        assert_eq!(api.url("notes"), "http://notes.test/notes");
    }

    #[test]
    fn a_saved_note_carries_its_title_and_a_time() {
        let note = Note::saved("Shopping");
        assert_eq!(note.title, "Shopping");
        assert!(!note.updated_at.is_empty());
    }
}
