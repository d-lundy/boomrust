//! Short movements that show where something comes from. None of them runs while nothing happens,
//! and GPUI skips them all when the system asks for less motion.

use std::time::Duration;

use gpui::{Animation, AnimationExt, App, ElementId, Styled, ease_out_quint, prelude::*, px};

fn quick(milliseconds: u64) -> Animation {
    Animation::new(Duration::from_millis(milliseconds)).with_easing(ease_out_quint())
}

/// Fades in while moving to its place from `down` below it, or above if negative.
pub fn rise<E: Styled + IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    down: f32,
) -> impl IntoElement {
    element
        .relative()
        .with_animation(id, quick(240), move |element, t| {
            element.opacity(t).top(px(down * (1.0 - t)))
        })
}

/// Only fades in.
pub fn fade<E: Styled + IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(id, quick(200), |element, t| element.opacity(t))
}

/// Does what the system says about motion.
#[cfg(not(target_os = "linux"))]
pub fn follow_system(cx: &mut App) {
    cx.set_reduce_motion(crate::platform::system::wants_less_motion());
}

/// The same, but here another program has to answer, and the window does not wait for it.
#[cfg(target_os = "linux")]
pub fn follow_system(cx: &mut App) {
    let answer = cx
        .background_executor()
        .spawn(async { crate::platform::system::wants_less_motion() });
    cx.spawn(async move |cx| {
        let less = answer.await;
        cx.update(|cx| cx.set_reduce_motion(less));
    })
    .detach();
}
