//! [`Nested`], the box that holds what is inside a node of the tree.

use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::{self, Debug, Write};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// The part of a node that is inside it: the inner schedule of a limited hold,
/// the components of a compound, the items of a JSON array.
///
/// It reads like a `Box`. Dropping, cloning, comparing and formatting a tree
/// of these does not use the call stack for its depth, so a tree can be as deep
/// as memory allows. A clone shares the content until one of the two is
/// changed.
pub struct Nested<T: Send + Sync + 'static>(
    /// `None` only while it is being dropped or taken apart.
    Option<Arc<T>>,
);

impl<T: Send + Sync + 'static> Nested<T> {
    /// Put `value` inside a node.
    pub fn new(value: T) -> Self {
        Self(Some(Arc::new(value)))
    }

    /// Take the content out. It is cloned when another tree shares it.
    pub fn into_inner(mut self) -> T
    where
        T: Clone,
    {
        Arc::unwrap_or_clone(self.0.take().expect("content is there until the drop"))
    }
}

impl<T: Send + Sync + 'static> Deref for Nested<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0.as_ref().expect("content is there until the drop")
    }
}

impl<T: Clone + Send + Sync + 'static> DerefMut for Nested<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(self.0.as_mut().expect("content is there until the drop"))
    }
}

impl<T: Send + Sync + 'static> AsRef<T> for Nested<T> {
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: Send + Sync + 'static> From<T> for Nested<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: Default + Send + Sync + 'static> Default for Nested<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<A, T: FromIterator<A> + Send + Sync + 'static> FromIterator<A> for Nested<T> {
    fn from_iter<I: IntoIterator<Item = A>>(items: I) -> Self {
        Self::new(items.into_iter().collect())
    }
}

impl<T: IntoIterator + Clone + Send + Sync + 'static> IntoIterator for Nested<T> {
    type Item = T::Item;
    type IntoIter = T::IntoIter;

    fn into_iter(self) -> T::IntoIter {
        self.into_inner().into_iter()
    }
}

impl<'a, T: Send + Sync + 'static> IntoIterator for &'a Nested<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (**self).into_iter()
    }
}

impl<T: Send + Sync + 'static> Clone for Nested<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

// Dropping, comparing and formatting follow one pattern. The outermost call
// opens a list for this thread; an inner call finds the list open, adds its
// content to it and returns. The outermost call then works through the list.

/// Closes the list of `slot` when the outermost call ends, by a panic too.
struct Close<L: 'static>(&'static std::thread::LocalKey<RefCell<Option<L>>>);

impl<L> Drop for Close<L> {
    fn drop(&mut self) {
        let list = self.0.try_with(|slot| slot.borrow_mut().take());
        drop(list);
    }
}

type Garbage = Vec<Arc<dyn Any + Send + Sync>>;

thread_local! {
    static DROPPING: RefCell<Option<Garbage>> = const { RefCell::new(None) };
}

impl<T: Send + Sync + 'static> Drop for Nested<T> {
    fn drop(&mut self) {
        let Some(content) = self.0.take() else { return };
        let mut content: Option<Arc<dyn Any + Send + Sync>> = Some(content);
        // The thread may be ending; the content is then dropped in place.
        let outermost = DROPPING.try_with(|slot| {
            let mut slot = slot.borrow_mut();
            let outermost = slot.is_none();
            slot.get_or_insert_with(Vec::new).extend(content.take());
            outermost
        });
        if outermost != Ok(true) {
            return;
        }
        let _close = Close(&DROPPING);
        while let Some(next) =
            DROPPING.with(|slot| slot.borrow_mut().as_mut().and_then(Vec::pop))
        {
            drop(next);
        }
    }
}

/// Compares one pair of contents.
type Comparison = Box<dyn FnOnce() -> bool>;

thread_local! {
    static COMPARING: RefCell<Option<Vec<Comparison>>> = const { RefCell::new(None) };
}

impl<T: PartialEq + Send + Sync + 'static> PartialEq for Nested<T> {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.clone(), other.clone());
        let outermost = COMPARING.with(|slot| {
            let mut slot = slot.borrow_mut();
            let outermost = slot.is_none();
            slot.get_or_insert_with(Vec::new).push(Box::new(move || *a == *b));
            outermost
        });
        if !outermost {
            // The outermost comparison answers for this pair.
            return true;
        }
        let _close = Close(&COMPARING);
        while let Some(same) =
            COMPARING.with(|slot| slot.borrow_mut().as_mut().and_then(Vec::pop))
        {
            if !same() {
                return false;
            }
        }
        true
    }
}

/// Writes one content, in the pretty form or not.
type Formatting = Box<dyn FnOnce(bool) -> String>;

thread_local! {
    static FORMATTING: RefCell<Option<VecDeque<Formatting>>> = const { RefCell::new(None) };
}

/// Stands for a content in the text of the node around it. `Debug` escapes it
/// in the strings of the tree.
const HOLE: char = '\u{E000}';

impl<T: Debug + Send + Sync + 'static> Debug for Nested<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let content = self.clone();
        let write: Formatting = Box::new(move |pretty| {
            if pretty {
                format!("{:#?}", *content)
            } else {
                format!("{:?}", *content)
            }
        });
        let write = FORMATTING.with(|slot| match slot.borrow_mut().as_mut() {
            Some(holes) => {
                holes.push_back(write);
                None
            }
            None => Some(write),
        });
        let Some(write) = write else {
            return f.write_char(HOLE);
        };

        let pretty = f.alternate();
        // The text that is left to write of each node around the current one,
        // with its indentation and the contents for its holes.
        let mut around = vec![Written::new(write, pretty, 0)];
        while let Some(node) = around.last_mut() {
            let rest = &node.text[node.from..];
            let (upto, hole) = match rest.find(HOLE) {
                Some(at) => (at, true),
                None => (rest.len(), false),
            };
            for (i, line) in rest[..upto].split('\n').enumerate() {
                if i > 0 {
                    write!(f, "\n{:1$}", "", node.indent)?;
                }
                f.write_str(line)?;
            }
            if !hole {
                around.pop();
                continue;
            }
            let line = node.text[..node.from + upto].rsplit('\n').next().unwrap_or("");
            let indent = node.indent + line.len() - line.trim_start_matches(' ').len();
            node.from += upto + HOLE.len_utf8();
            let inner = node.holes.pop_front().expect("one content for each hole");
            around.push(Written::new(inner, pretty, indent));
        }
        Ok(())
    }
}

struct Written {
    text: String,
    from: usize,
    indent: usize,
    holes: VecDeque<Formatting>,
}

impl Written {
    fn new(write: Formatting, pretty: bool, indent: usize) -> Self {
        FORMATTING.with(|slot| *slot.borrow_mut() = Some(VecDeque::new()));
        let close = Close(&FORMATTING);
        let text = write(pretty);
        let holes = FORMATTING.with(|slot| slot.borrow_mut().take()).unwrap_or_default();
        drop(close);
        Self { text, from: 0, indent, holes }
    }
}
