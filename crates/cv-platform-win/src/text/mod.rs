//! Redrawn text on Windows (roadmap Phase 14, ADR 0061 to 0068). So far the drawing: a run at 1x for
//! the check against the picture, and the glyph masks of the runs that passed at the zoomed size.
//! The text thread, which reads the runs and calls this, is roadmap 14.4. Never call it from the
//! render thread.

mod draw;

pub use draw::{NotDrawn, Placed, TextDrawer};
