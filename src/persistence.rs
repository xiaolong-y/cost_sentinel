//! Session state persistence using simple JSON file

use crate::cost::CostState;
use std::fs;
use std::io;
use std::path::PathBuf;

/// Get the session file path
fn session_path() -> PathBuf {
    // Use XDG_STATE_HOME or fallback to ~/.local/state
    let state_dir = std::env::var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs_fallback().join(".local").join("state")
        });

    state_dir.join("cost_sentinel").join("session.json")
}

/// Fallback for home directory
fn dirs_fallback() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Check if a session file exists
pub fn session_exists() -> bool {
    session_path().exists()
}

/// Load session from disk
pub fn load_session() -> Option<CostState> {
    let path = session_path();
    let content = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&content).ok()
}

/// Save session to disk
pub fn save_session(state: &CostState) -> io::Result<()> {
    let path = session_path();

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let content = serde_json::to_string_pretty(state)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    fs::write(&path, content)
}

/// Clear the session file
pub fn clear_session() -> io::Result<()> {
    let path = session_path();
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::Model;

    #[test]
    fn test_session_roundtrip() {
        // This test would need a temp directory in real usage
        let state = CostState::new(Model::Opus4, 10.0, 200_000);
        let json = serde_json::to_string(&state).unwrap();
        let loaded: CostState = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.model, Model::Opus4);
    }
}
