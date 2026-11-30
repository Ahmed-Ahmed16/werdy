//! Several copies of the web app can share one device storage: two browser
//! tabs, or a tab and the home screen app. A job that reads a shared account
//! file and writes it back runs under this lock, so two copies cannot both
//! read the old value before either writes.

use std::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

/// Work that reads a shared account file and writes it back.
pub type Job = Box<dyn FnOnce()>;

/// Runs account jobs one copy of the app at a time.
pub trait TabLock {
    /// Runs `job` once this copy holds the lock: at once when no other copy
    /// can hold it, or later when another copy holds it now. The lock is free
    /// again when `job` returns.
    fn run(&self, job: Job);
}

/// A native build is the only copy of the app using its files, so a job
/// never waits.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub struct NoLock;

#[cfg(any(test, not(target_arch = "wasm32")))]
impl TabLock for NoLock {
    fn run(&self, job: Job) {
        job();
    }
}

/// The browser's Web Locks API (`navigator.locks`), shared by every copy of
/// the app on this origin.
#[cfg(target_arch = "wasm32")]
pub struct WebLock;

#[cfg(target_arch = "wasm32")]
const LOCK_NAME: &str = "werdy.account";

#[cfg(target_arch = "wasm32")]
impl TabLock for WebLock {
    fn run(&self, job: Job) {
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};
        let job = Rc::new(RefCell::new(Some(job)));
        let run_job = |job: &Rc<RefCell<Option<Job>>>| {
            let taken = job.borrow_mut().take();
            if let Some(taken) = taken {
                taken();
            }
        };
        let granted = {
            let job = job.clone();
            // The callback returns nothing, so the lock is released as soon
            // as the job returns.
            Closure::once_into_js(move |_lock: JsValue| run_job(&job))
        };
        let requested = web_locks().and_then(|(locks, request)| {
            request
                .call2(&locks, &JsValue::from_str(LOCK_NAME), &granted)
                .ok()?
                .dyn_into::<js_sys::Promise>()
                .ok()
        });
        match requested {
            // A request the browser refuses, such as from a page without its
            // own storage, runs the job the way a browser without locks does.
            Some(promise) => wasm_bindgen_futures::spawn_local(async move {
                if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                    run_job(&job);
                }
            }),
            // Without Web Locks the job runs at once, as it did before.
            None => run_job(&job),
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn web_locks() -> Option<(wasm_bindgen::JsValue, js_sys::Function)> {
    use wasm_bindgen::JsCast;
    let navigator = web_sys::window()?.navigator();
    let locks = js_sys::Reflect::get(&navigator, &"locks".into()).ok()?;
    if locks.is_undefined() || locks.is_null() {
        return None;
    }
    let request = js_sys::Reflect::get(&locks, &"request".into())
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    Some((locks, request))
}

/// The Web Locks API as two copies of the app on one device see it: a job
/// asked for while another copy holds the lock waits until that job ends.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct QueueLock {
    held: std::cell::Cell<bool>,
    waiting: RefCell<std::collections::VecDeque<Job>>,
}

#[cfg(test)]
impl TabLock for QueueLock {
    fn run(&self, job: Job) {
        if self.held.replace(true) {
            self.waiting.borrow_mut().push_back(job);
            return;
        }
        job();
        loop {
            let next = self.waiting.borrow_mut().pop_front();
            let Some(next) = next else { break };
            next();
        }
        self.held.set(false);
    }
}

/// Runs `job` under `lock` and hands back its result. `None` means the job
/// was dropped without running, for example while the page closes.
pub(crate) async fn locked<T: 'static>(
    lock: &dyn TabLock,
    job: impl FnOnce() -> T + 'static,
) -> Option<T> {
    let (sender, receiver) = oneshot();
    lock.run(Box::new(move || sender.send(job())));
    receiver.await
}

/// The lock this build uses.
pub fn open() -> Rc<dyn TabLock> {
    #[cfg(target_arch = "wasm32")]
    {
        Rc::new(WebLock)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Rc::new(NoLock)
    }
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    closed: bool,
}

/// Hands a job's result back to the async code that asked for the lock.
pub(crate) struct Sender<T>(Rc<RefCell<Slot<T>>>);

/// Resolves to the job's result, or to `None` if the job was dropped
/// without running.
pub(crate) struct Receiver<T>(Rc<RefCell<Slot<T>>>);

pub(crate) fn oneshot<T>() -> (Sender<T>, Receiver<T>) {
    let slot = Rc::new(RefCell::new(Slot {
        value: None,
        waker: None,
        closed: false,
    }));
    (Sender(slot.clone()), Receiver(slot))
}

impl<T> Sender<T> {
    pub(crate) fn send(self, value: T) {
        self.0.borrow_mut().value = Some(value);
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut slot = self.0.borrow_mut();
            slot.closed = true;
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Future for Receiver<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<T>> {
        let mut slot = self.0.borrow_mut();
        if let Some(value) = slot.value.take() {
            return Poll::Ready(Some(value));
        }
        if slot.closed {
            return Poll::Ready(None);
        }
        slot.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
        Pin::new(future).poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn a_receiver_waits_for_the_value_then_returns_it() {
        let (sender, mut receiver) = oneshot();
        assert!(poll(&mut receiver).is_pending());
        sender.send(7);
        assert_eq!(poll(&mut receiver), Poll::Ready(Some(7)));
    }

    #[test]
    fn a_job_dropped_without_running_resolves_to_none() {
        let (sender, mut receiver) = oneshot::<u8>();
        assert!(poll(&mut receiver).is_pending());
        drop(sender);
        assert_eq!(poll(&mut receiver), Poll::Ready(None));
    }

    #[test]
    fn no_lock_runs_the_job_at_once() {
        let ran = Rc::new(RefCell::new(false));
        let flag = ran.clone();
        NoLock.run(Box::new(move || *flag.borrow_mut() = true));
        assert!(*ran.borrow());
    }
}
