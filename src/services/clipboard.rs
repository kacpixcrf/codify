use arboard::Clipboard;

use crate::error::AppError;

pub fn write_clipboard_text(text: &str) -> Result<(), AppError> {
    let mut clipboard = Clipboard::new().map_err(|err| AppError::Clipboard(err.to_string()))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|err| AppError::Clipboard(err.to_string()))?;
    Ok(())
}

pub fn read_clipboard_text() -> Result<String, AppError> {
    let mut clipboard = Clipboard::new().map_err(|err| AppError::Clipboard(err.to_string()))?;
    clipboard
        .get_text()
        .map_err(|err| AppError::Clipboard(err.to_string()))
}
