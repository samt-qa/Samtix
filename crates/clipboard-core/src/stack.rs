//! Paste stack: while collecting, every copy is pushed; each paste then takes
//! the next item, first-in-first-out (default) or last-in-first-out.

use std::collections::VecDeque;

use crate::config::StackOrder;
use crate::history::Content;

/// Items kept at most; older ones are dropped while collecting.
pub const MAX_STACK: usize = 100;

#[derive(Debug, Clone)]
pub struct PasteStack {
    items: VecDeque<Content>,
    order: StackOrder,
    pasted: usize,
}

impl PasteStack {
    pub fn new(order: StackOrder) -> Self {
        Self {
            items: VecDeque::new(),
            order,
            pasted: 0,
        }
    }

    pub fn set_order(&mut self, order: StackOrder) {
        self.order = order;
    }

    /// Push a copied item. Copying the same thing twice in a row is ignored
    /// (some apps put the selection on the clipboard twice).
    pub fn push(&mut self, item: Content) {
        if item.is_empty() || self.items.back() == Some(&item) {
            return;
        }
        if self.items.len() == MAX_STACK {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    /// The item for the next paste, removed from the stack.
    pub fn next_item(&mut self) -> Option<Content> {
        let item = match self.order {
            StackOrder::Fifo => self.items.pop_front(),
            StackOrder::Lifo => self.items.pop_back(),
        };
        if item.is_some() {
            self.pasted += 1;
        }
        item
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many items were pasted since the stack started.
    pub fn pasted(&self) -> usize {
        self.pasted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Content {
        Content::text(s)
    }

    #[test]
    fn fifo_pastes_in_copy_order() {
        let mut s = PasteStack::new(StackOrder::Fifo);
        for x in ["a", "b", "c"] {
            s.push(t(x));
        }
        assert_eq!(s.len(), 3);
        assert_eq!(s.next_item(), Some(t("a")));
        assert_eq!(s.next_item(), Some(t("b")));
        s.push(t("d"));
        assert_eq!(s.next_item(), Some(t("c")));
        assert_eq!(s.next_item(), Some(t("d")));
        assert_eq!(s.next_item(), None);
        assert_eq!(s.pasted(), 4);
        assert!(s.is_empty());
    }

    #[test]
    fn lifo_pastes_newest_first() {
        let mut s = PasteStack::new(StackOrder::Lifo);
        for x in ["a", "b", "c"] {
            s.push(t(x));
        }
        assert_eq!(s.next_item(), Some(t("c")));
        s.set_order(StackOrder::Fifo);
        assert_eq!(s.next_item(), Some(t("a")));
    }

    #[test]
    fn ignores_repeats_and_empty_and_caps_size() {
        let mut s = PasteStack::new(StackOrder::Fifo);
        s.push(t("a"));
        s.push(t("a"));
        s.push(t("  "));
        assert_eq!(s.len(), 1);
        s.push(t("b"));
        s.push(t("a"));
        assert_eq!(s.len(), 3, "only consecutive repeats are dropped");
        for i in 0..MAX_STACK {
            s.push(t(&i.to_string()));
        }
        assert_eq!(s.len(), MAX_STACK);
        assert_eq!(s.next_item(), Some(t("0")), "oldest were dropped");
    }
}
