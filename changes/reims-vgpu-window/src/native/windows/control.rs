//! The control socket on Windows: not written yet (phase B). This keeps the types the window
//! code uses. Nothing is listened for and nothing is sent.

use std::sync::Arc;

use crate::decor::{Atlas, Rotation};

/// What the UI thread is asked to do, the atlas read.
pub(crate) enum Control {
    /// Show the bar with these buttons.
    Toolbar {
        /// Their images.
        atlas: Arc<Atlas>,
        /// Their ids, in the atlas's order.
        ids: Vec<String>,
    },
    /// Hide the bar.
    ToolbarOff,
    /// Turn the image.
    Rotate(Rotation),
}

/// Starts the control socket where it is asked for: none on Windows yet.
pub(crate) fn start() {}

/// Sends a line to the control's client: none on Windows yet.
pub(crate) fn send(_line: String) {}
