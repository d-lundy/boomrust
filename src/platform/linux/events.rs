//! Work for the main thread: from other threads, and after a while.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::Future,
    marker::PhantomData,
    pin::Pin,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    task::{Context, Poll, Waker},
    thread,
    time::{Duration, Instant},
};

/// Shows that code runs on the main thread, which owns the state of the app.
#[derive(Clone, Copy)]
pub struct MainThread(PhantomData<*const ()>);

/// Call this only on the thread that `main` runs on.
pub fn main_thread() -> MainThread {
    MainThread(PhantomData)
}

type Work = Box<dyn FnOnce()>;

static QUEUE: Mutex<VecDeque<Box<dyn FnOnce() + Send>>> = Mutex::new(VecDeque::new());
static ARRIVED: Condvar = Condvar::new();

thread_local! {
    static TIMERS: RefCell<Vec<(Instant, Work)>> = const { RefCell::new(Vec::new()) };
    static QUIT: Cell<bool> = const { Cell::new(false) };
}

fn queue() -> MutexGuard<'static, VecDeque<Box<dyn FnOnce() + Send>>> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `work` on the main thread, after everything that is already waiting.
pub fn on_main_thread(work: impl FnOnce() + Send + 'static) {
    queue().push_back(Box::new(work));
    ARRIVED.notify_one();
}

/// Call this on the main thread only.
pub fn after(milliseconds: u64, work: impl FnOnce() + 'static) {
    let time = Instant::now() + Duration::from_millis(milliseconds);
    TIMERS.with_borrow_mut(|timers| timers.push((time, Box::new(work))));
}

pub fn run(_: MainThread) {
    while !QUIT.get() {
        step();
    }
}

pub fn quit() {
    QUIT.set(true);
}

fn due_timer() -> Option<Work> {
    TIMERS.with_borrow_mut(|timers| {
        let now = Instant::now();
        let at = timers.iter().position(|(time, _)| *time <= now)?;
        Some(timers.remove(at).1)
    })
}

/// Waits for one piece of work and does it.
fn step() {
    if let Some(work) = due_timer() {
        return work();
    }
    let next = TIMERS.with_borrow(|timers| timers.iter().map(|(time, _)| *time).min());
    let mut waiting = queue();
    if waiting.is_empty() {
        waiting = match next {
            Some(time) => {
                let left = time.saturating_duration_since(Instant::now());
                let result = ARRIVED.wait_timeout(waiting, left);
                result.unwrap_or_else(PoisonError::into_inner).0
            }
            None => ARRIVED
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner),
        };
    }
    let work = waiting.pop_front();
    drop(waiting);
    if let Some(work) = work {
        work();
    }
}

/// Does `work` on a thread of its own. Everything else goes on until it is done, so nothing may
/// be borrowed here.
pub fn wait_for<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    let (done, result) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(work());
        // Only to wake up the main thread.
        on_main_thread(|| {});
    });
    loop {
        match result.try_recv() {
            Ok(result) => return result,
            Err(mpsc::TryRecvError::Empty) => step(),
            Err(mpsc::TryRecvError::Disconnected) => panic!("the work failed"),
        }
    }
}

/// The result of work on another thread.
struct Later<R>(Arc<Mutex<(Option<R>, Option<Waker>)>>);

impl<R> Future for Later<R> {
    type Output = R;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<R> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match state.0.take() {
            Some(result) => Poll::Ready(result),
            None => {
                state.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The same for the windows, which have a loop of their own.
pub fn later<R: Send + 'static>(
    work: impl FnOnce() -> R + Send + 'static,
) -> impl Future<Output = R> {
    let state = Arc::new(Mutex::new((None, None::<Waker>)));
    let later = Later(state.clone());
    thread::spawn(move || {
        let result = work();
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = Some(result);
        if let Some(waker) = state.1.take() {
            waker.wake();
        }
    });
    later
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_and_timers_run_while_something_else_waits() {
        thread_local!(static DONE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) });
        after(30, || DONE.with_borrow_mut(|done| done.push(2)));
        after(1, || DONE.with_borrow_mut(|done| done.push(1)));
        let answer = wait_for(|| {
            thread::sleep(Duration::from_millis(100));
            7
        });
        assert_eq!(answer, 7);
        DONE.with_borrow(|done| assert_eq!(*done, [1, 2]));
        assert_eq!(futures_lite::future::block_on(later(|| 8)), 8);
    }
}
