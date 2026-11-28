//! An in-process notes server for harness tests and offline demos.
//!
//! [`Handle`] implements [`NotesApi`] over a shared store and reports every call down a
//! channel, so a test can read what the app sent with [`Handle::calls`]. It is cheap to clone:
//! keep one clone and box the other into `notes::program`.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use iced::futures::FutureExt;
use iced::futures::future::BoxFuture;

use crate::api::{ApiError, Note, NotesApi, Summary};
use crate::desktop::Desktop;

/// A call the app made, with what it sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    List,
    Open(String),
    Save(Note),
}

#[derive(Debug)]
struct Shared {
    notes: Mutex<Vec<Note>>,
    offline: Mutex<bool>,
    sender: Mutex<Sender<Call>>,
    receiver: Mutex<Receiver<Call>>,
}

/// The fake server. Clones share one store and one call log.
#[derive(Debug, Clone)]
pub struct Handle {
    shared: Arc<Shared>,
}

impl Default for Handle {
    fn default() -> Self {
        Self::new()
    }
}

impl Handle {
    /// A server holding the sample notes.
    pub fn new() -> Self {
        Self::with_notes(sample_notes())
    }

    pub fn with_notes(notes: Vec<Note>) -> Self {
        let (sender, receiver) = channel();
        Self {
            shared: Arc::new(Shared {
                notes: Mutex::new(notes),
                offline: Mutex::new(false),
                sender: Mutex::new(sender),
                receiver: Mutex::new(receiver),
            }),
        }
    }

    /// Makes every later call fail with [`ApiError::Offline`], or work again.
    pub fn set_offline(&self, offline: bool) {
        *self
            .shared
            .offline
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = offline;
    }

    /// The calls made since the last time this was asked, oldest first.
    pub fn calls(&self) -> Vec<Call> {
        let receiver = self
            .shared
            .receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        receiver.try_iter().collect()
    }

    /// The notes the server holds now.
    pub fn notes(&self) -> Vec<Note> {
        self.shared
            .notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn record(&self, call: Call) -> Result<(), ApiError> {
        // The receiver lives as long as the sender, in the same `Shared`, so a send cannot fail.
        let _ = self
            .shared
            .sender
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(call);
        let offline = *self
            .shared
            .offline
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if offline {
            return Err(ApiError::Offline);
        }
        Ok(())
    }

    fn answer_list(&self) -> Result<Vec<Summary>, ApiError> {
        self.record(Call::List)?;
        Ok(self.notes().iter().map(Note::summary).collect())
    }

    fn answer_open(&self, id: String) -> Result<Note, ApiError> {
        self.record(Call::Open(id.clone()))?;
        self.notes()
            .into_iter()
            .find(|note| note.id == id)
            .ok_or(ApiError::NotFound)
    }

    fn answer_save(&self, note: Note) -> Result<Note, ApiError> {
        self.record(Call::Save(note.clone()))?;
        let mut notes = self
            .shared
            .notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let saved = Note {
            updated_at: "just now".to_owned(),
            ..note
        };
        match notes.iter_mut().find(|held| held.id == saved.id) {
            Some(held) => *held = saved.clone(),
            None => notes.push(saved.clone()),
        }
        Ok(saved)
    }
}

impl NotesApi for Handle {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Summary>, ApiError>> {
        let answer = self.answer_list();
        async move { answer }.boxed()
    }

    fn open(&self, id: String) -> BoxFuture<'static, Result<Note, ApiError>> {
        let answer = self.answer_open(id);
        async move { answer }.boxed()
    }

    fn save(&self, note: Note) -> BoxFuture<'static, Result<Note, ApiError>> {
        let answer = self.answer_save(note);
        async move { answer }.boxed()
    }
}

/// The notes a fresh fake server holds.
pub fn sample_notes() -> Vec<Note> {
    vec![
        Note {
            id: "n1".to_owned(),
            title: "Garden plan".to_owned(),
            body: "Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)".to_owned(),
            updated_at: "Monday".to_owned(),
        },
        Note {
            id: "n2".to_owned(),
            title: "Reading list".to_owned(),
            body: "Finish the novel.".to_owned(),
            updated_at: "Tuesday".to_owned(),
        },
    ]
}

/// A desktop that opens nothing and whose picker is always cancelled.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDesktop;

impl Desktop for NoDesktop {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }

    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>> {
        async { None }.boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_save_is_logged_and_kept() {
        let server = Handle::new();
        let app_side = server.clone();
        let saved = app_side
            .save(Note::new("n1", "Garden plan", "Dig the beds. Then water."))
            .await
            .unwrap();
        assert_eq!(saved.body, "Dig the beds. Then water.");
        assert_eq!(
            server.calls(),
            [Call::Save(Note::new(
                "n1",
                "Garden plan",
                "Dig the beds. Then water."
            ))]
        );
        assert_eq!(
            app_side.open("n1".to_owned()).await.unwrap().body,
            saved.body
        );
        assert!(
            server
                .calls()
                .iter()
                .all(|call| matches!(call, Call::Open(_)))
        );
    }

    #[tokio::test]
    async fn offline_calls_fail_but_are_still_logged() {
        let server = Handle::new();
        server.set_offline(true);
        assert_eq!(server.list().await, Err(ApiError::Offline));
        assert_eq!(server.calls(), [Call::List]);
    }

    #[tokio::test]
    async fn an_unknown_note_is_not_found() {
        let server = Handle::with_notes(Vec::new());
        assert_eq!(
            server.open("missing".to_owned()).await,
            Err(ApiError::NotFound)
        );
    }
}
