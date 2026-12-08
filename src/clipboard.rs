//! Clipboard I/O lives outside text editing so workflows can use a fake backend.

use anyhow::{Context, Result};

pub trait Clipboard {
    fn get_text(&mut self) -> Result<String>;
    fn set_text(&mut self, text: String) -> Result<()>;
}

/// Headless callers use a session-local clipboard instead of touching the desktop.
#[derive(Default)]
pub struct MemoryClipboard(pub String);

impl Clipboard for MemoryClipboard {
    fn get_text(&mut self) -> Result<String> {
        Ok(self.0.clone())
    }

    fn set_text(&mut self, text: String) -> Result<()> {
        self.0 = text;
        Ok(())
    }
}

/// Keep the native clipboard alive: on X11/Wayland it owns copied text until
/// another application takes ownership. Initialize lazily and retry on failure.
#[derive(Default)]
pub struct SystemClipboard {
    native: Option<arboard::Clipboard>,
}

impl SystemClipboard {
    fn native(&mut self) -> Result<&mut arboard::Clipboard> {
        if self.native.is_none() {
            self.native = Some(arboard::Clipboard::new().context("System clipboard unavailable")?);
        }
        Ok(self.native.as_mut().unwrap())
    }
}

impl Clipboard for SystemClipboard {
    fn get_text(&mut self) -> Result<String> {
        self.native()?
            .get_text()
            .context("Could not read clipboard text")
    }

    fn set_text(&mut self, text: String) -> Result<()> {
        self.native()?
            .set_text(text)
            .context("Could not copy text to clipboard")
    }
}
