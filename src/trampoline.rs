//! Runs recursive functions without using the call stack for the recursion.
//!
//! A recursive function is written as an `async fn`, so the compiler turns it
//! into a state machine. Where it would call itself, it awaits
//! [`Trampoline::enter`], which leaves its state on the heap and hands the
//! inner call to the loop of [`Trampoline::run`]. How deep the input can nest
//! is then bounded by memory and not by the stack of the caller.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::{pin, Pin};
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

type Task = Pin<Box<dyn Future<Output = ()>>>;

/// An inner call, in a box because its type contains itself.
pub(crate) type Call<T> = Pin<Box<dyn Future<Output = T>>>;

/// The calls that wait to be started. Clones share them.
#[derive(Clone, Default)]
pub(crate) struct Trampoline {
    entered: Rc<RefCell<Option<Task>>>,
}

/// Nothing here waits for an event: a call that is pending goes on when the
/// inner call it entered has returned.
struct Unused;

impl Wake for Unused {
    fn wake(self: Arc<Self>) {}
}

impl Trampoline {
    /// Run `call` and every call it enters.
    pub(crate) fn run<T>(&self, call: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(Unused));
        let mut cx = Context::from_waker(&waker);
        let mut outermost = pin!(call);
        let mut suspended: Vec<Task> = Vec::new();
        loop {
            if let Some(mut task) = suspended.pop() {
                if task.as_mut().poll(&mut cx).is_pending() {
                    suspended.push(task);
                }
            } else if let Poll::Ready(value) = outermost.as_mut().poll(&mut cx) {
                return value;
            }
            suspended.extend(self.entered.borrow_mut().take());
        }
    }

    /// Make an inner call and wait for its value.
    pub(crate) async fn enter<T: 'static>(&self, call: Call<T>) -> T {
        let value = Rc::new(Cell::new(None));
        let slot = Rc::clone(&value);
        let task: Task = Box::pin(async move { slot.set(Some(call.await)) });
        let previous = self.entered.borrow_mut().replace(task);
        debug_assert!(previous.is_none(), "one call enters one inner call at a time");
        std::future::poll_fn(move |_| value.take().map_or(Poll::Pending, Poll::Ready)).await
    }
}
