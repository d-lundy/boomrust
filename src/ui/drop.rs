//! Files that are dropped on a window.

use std::path::PathBuf;

use gpui::{Canvas, Context, DragMoveEvent, ExternalPaths, MouseUpEvent, canvas, prelude::*};

/// A window that takes files.
pub trait TakesFiles: Sized + 'static {
    /// Files that the user drags over the window right now.
    fn dragged(&mut self) -> &mut Vec<PathBuf>;
    fn take(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>);
}

/// Goes on the outermost part of the window.
pub fn watch<V: TakesFiles, E: InteractiveElement>(page: E, cx: &mut Context<V>) -> E {
    page.on_drag_move(
        cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
            *this.dragged() = event.drag(cx).paths().to_vec();
        }),
    )
}

/// Goes behind everything else. GPUI ignores a drop if a key was the last thing before it, so this
/// takes it.
pub fn area<V: TakesFiles>(cx: &mut Context<V>) -> Canvas<()> {
    let view = cx.weak_entity();
    let listen = move |_, (), window: &mut gpui::Window, _: &mut gpui::App| {
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() {
                let is_dropping = cx.has_active_drag();
                let _ = view.update(cx, |this, cx| {
                    let paths = std::mem::take(this.dragged());
                    if is_dropping && !paths.is_empty() {
                        this.take(paths, cx);
                    }
                });
            }
        });
    };
    canvas(|_, _, _| (), listen).absolute().size_full()
}
