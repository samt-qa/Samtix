//! The clipboard history: most recent first, duplicates collapse into one
//! entry that moves to the top, pinned entries never expire and are never
//! evicted, and everything else is bounded by count, age and total size.

use std::sync::Arc;

use crate::formats::Bgra;
use crate::{DAY_MS, Millis, fnv1a, text};

/// Characters of an entry that are indexed for search.
const SEARCH_CHARS: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextContent {
    pub text: String,
    /// `HTML Format` block as copied (CF_HTML), if rich text is kept.
    pub html: Option<Vec<u8>>,
    /// `Rich Text Format` block, if rich text is kept.
    pub rtf: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageContent {
    pub width: u32,
    pub height: u32,
    pub png: Arc<Vec<u8>>,
    /// Small preview for the list; rebuilt from `png` when loaded from disk.
    pub thumb: Option<Arc<Bgra>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(TextContent),
    Image(ImageContent),
    Files(Vec<String>),
}

impl Content {
    pub fn text(s: impl Into<String>) -> Self {
        Self::Text(TextContent {
            text: s.into(),
            html: None,
            rtf: None,
        })
    }

    /// Identity used for de-duplication (rich formats do not count: copying
    /// the same words from two apps is the same item).
    pub fn hash(&self) -> u64 {
        match self {
            Content::Text(t) => fnv1a(&[b"t", t.text.as_bytes()]),
            Content::Image(i) => fnv1a(&[b"i", &i.png]),
            Content::Files(f) => {
                let joined = f.join("\n");
                fnv1a(&[b"f", joined.as_bytes()])
            }
        }
    }

    fn same_item(&self, other: &Content) -> bool {
        match (self, other) {
            (Content::Text(a), Content::Text(b)) => a.text == b.text,
            (Content::Image(a), Content::Image(b)) => a.png == b.png,
            (Content::Files(a), Content::Files(b)) => a == b,
            _ => false,
        }
    }

    /// Bytes held in memory for this content.
    pub fn bytes(&self) -> usize {
        match self {
            Content::Text(t) => {
                t.text.len()
                    + t.html.as_ref().map_or(0, Vec::len)
                    + t.rtf.as_ref().map_or(0, Vec::len)
            }
            Content::Image(i) => i.png.len() + i.thumb.as_ref().map_or(0, |t| t.pixels.len()),
            Content::Files(f) => f.iter().map(String::len).sum(),
        }
    }

    /// Text searched by the popup filter.
    pub fn search_text(&self) -> String {
        let raw = match self {
            Content::Text(t) => t.text.chars().take(SEARCH_CHARS).collect(),
            Content::Image(i) => format!("{}x{} {}×{}", i.width, i.height, i.width, i.height),
            Content::Files(f) => f.join(" "),
        };
        text::normalize(&raw)
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Content::Text(t) => t.text.trim().is_empty(),
            Content::Image(i) => i.png.is_empty(),
            Content::Files(f) => f.is_empty(),
        }
    }
}

/// Where an entry came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Local,
    /// Received from a paired PC (its display name).
    Remote(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    /// First time it was copied.
    pub created: Millis,
    /// Last time it was copied or pasted from the history (sort key).
    pub used: Millis,
    pub pinned: bool,
    pub origin: Origin,
    pub content: Content,
    pub hash: u64,
    norm: String,
}

impl Entry {
    pub fn new(id: u64, content: Content, origin: Origin, created: Millis, used: Millis) -> Self {
        Self {
            id,
            created,
            used,
            pinned: false,
            origin,
            hash: content.hash(),
            norm: content.search_text(),
            content,
        }
    }

    pub fn bytes(&self) -> usize {
        self.content.bytes() + self.norm.len()
    }

    pub fn matches(&self, query: &str) -> bool {
        text::matches(&self.norm, query)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_items: usize,
    pub max_bytes: usize,
    /// 0 = no age limit.
    pub keep_days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub id: u64,
    /// `false` when an equal entry existed and moved to the top.
    pub new: bool,
    /// Entries removed to stay within the limits (their files can go).
    pub evicted: Vec<Entry>,
}

#[derive(Debug, Default, Clone)]
pub struct History {
    entries: Vec<Entry>,
    next_id: u64,
}

impl History {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 1,
        }
    }

    /// Rebuild from stored entries (any order).
    pub fn from_entries(mut entries: Vec<Entry>) -> Self {
        entries.sort_by(|a, b| b.used.cmp(&a.used).then(b.id.cmp(&a.id)));
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        Self { entries, next_id }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn total_bytes(&self) -> usize {
        self.entries.iter().map(Entry::bytes).sum()
    }

    /// Add copied content. An equal entry is moved to the top instead (its
    /// pin is kept and its rich formats are refreshed).
    pub fn add(&mut self, content: Content, origin: Origin, now: Millis, limits: Limits) -> Added {
        let hash = content.hash();
        let existing = self
            .entries
            .iter()
            .position(|e| e.hash == hash && e.content.same_item(&content));
        let (id, new) = match existing {
            Some(i) => {
                let mut e = self.entries.remove(i);
                e.used = now.max(e.used);
                if let (Content::Text(old), Content::Text(t)) = (&mut e.content, &content)
                    && (t.html.is_some() || t.rtf.is_some())
                {
                    old.html.clone_from(&t.html);
                    old.rtf.clone_from(&t.rtf);
                }
                e.origin = origin;
                let id = e.id;
                self.entries.insert(0, e);
                (id, false)
            }
            None => {
                let id = self.next_id;
                self.next_id += 1;
                self.entries
                    .insert(0, Entry::new(id, content, origin, now, now));
                (id, true)
            }
        };
        let mut evicted = self.expire(now, limits.keep_days);
        evicted.extend(self.enforce(limits));
        Added { id, new, evicted }
    }

    /// Move an entry to the top (it was just pasted).
    pub fn touch(&mut self, id: u64, now: Millis) -> bool {
        let Some(i) = self.entries.iter().position(|e| e.id == id) else {
            return false;
        };
        let mut e = self.entries.remove(i);
        e.used = now.max(e.used);
        self.entries.insert(0, e);
        true
    }

    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.pinned = pinned;
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(i))
    }

    /// Remove everything except pinned entries.
    pub fn clear_unpinned(&mut self) -> Vec<Entry> {
        let (keep, gone) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|e| e.pinned);
        self.entries = keep;
        gone
    }

    /// Remove unpinned entries not used for `keep_days` days (0 = never).
    pub fn expire(&mut self, now: Millis, keep_days: u32) -> Vec<Entry> {
        if keep_days == 0 {
            return Vec::new();
        }
        let cutoff = now.saturating_sub(u64::from(keep_days) * DAY_MS);
        let (keep, gone) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|e| e.pinned || e.used >= cutoff);
        self.entries = keep;
        gone
    }

    /// Evict the oldest unpinned entries until the count and size limits
    /// hold. Pinned entries do not count against `max_items`.
    pub fn enforce(&mut self, limits: Limits) -> Vec<Entry> {
        let mut gone = Vec::new();
        loop {
            let unpinned = self.entries.iter().filter(|e| !e.pinned).count();
            let over_count = unpinned > limits.max_items;
            let over_size = self.total_bytes() > limits.max_bytes;
            if !(over_count || over_size) {
                break;
            }
            let Some(i) = self.entries.iter().rposition(|e| !e.pinned) else {
                break;
            };
            gone.push(self.entries.remove(i));
        }
        gone
    }

    /// Entries matching `query` (every term, Arabic-aware), most recent first.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.matches(query)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits {
        max_items: 3,
        max_bytes: 1 << 20,
        keep_days: 0,
    };

    fn texts(h: &History) -> Vec<String> {
        h.entries()
            .iter()
            .map(|e| match &e.content {
                Content::Text(t) => t.text.clone(),
                Content::Image(_) => "<img>".into(),
                Content::Files(f) => f.join(","),
            })
            .collect()
    }

    #[test]
    fn newest_first_and_duplicates_move_up() {
        let mut h = History::new();
        let a = h.add(Content::text("a"), Origin::Local, 1, L);
        h.add(Content::text("b"), Origin::Local, 2, L);
        assert!(a.new);
        let again = h.add(Content::text("a"), Origin::Local, 3, L);
        assert!(!again.new);
        assert_eq!(again.id, a.id, "same entry, same id");
        assert_eq!(texts(&h), ["a", "b"]);
        assert_eq!(h.get(a.id).map(|e| (e.created, e.used)), Some((1, 3)));
    }

    #[test]
    fn duplicate_refreshes_rich_text_and_keeps_pin() {
        let mut h = History::new();
        let id = h.add(Content::text("x"), Origin::Local, 1, L).id;
        h.set_pinned(id, true);
        let rich = Content::Text(TextContent {
            text: "x".into(),
            html: Some(b"<b>x</b>".to_vec()),
            rtf: None,
        });
        h.add(rich, Origin::Remote("Laptop".into()), 2, L);
        let e = h.get(id).expect("entry");
        assert!(e.pinned);
        assert_eq!(e.origin, Origin::Remote("Laptop".into()));
        assert!(matches!(&e.content, Content::Text(t) if t.html.is_some()));
    }

    #[test]
    fn count_limit_evicts_oldest_unpinned() {
        let mut h = History::new();
        let first = h.add(Content::text("1"), Origin::Local, 1, L).id;
        h.set_pinned(first, true);
        for (i, t) in ["2", "3", "4"].iter().enumerate() {
            h.add(Content::text(*t), Origin::Local, 2 + i as u64, L);
        }
        let r = h.add(Content::text("5"), Origin::Local, 10, L);
        assert_eq!(
            texts(&r.evicted.iter().cloned().collect::<HistoryVec>().0),
            ["2"]
        );
        assert_eq!(texts(&h), ["5", "4", "3", "1"], "pinned does not count");
    }

    /// Helper to reuse `texts` on evicted lists.
    struct HistoryVec(History);
    impl FromIterator<Entry> for HistoryVec {
        fn from_iter<I: IntoIterator<Item = Entry>>(iter: I) -> Self {
            Self(History {
                entries: iter.into_iter().collect(),
                next_id: 0,
            })
        }
    }

    #[test]
    fn size_limit_evicts_until_it_fits() {
        let mut h = History::new();
        let limits = Limits {
            max_items: 100,
            max_bytes: 250,
            keep_days: 0,
        };
        h.add(Content::text("a".repeat(100)), Origin::Local, 1, limits);
        h.add(Content::text("b".repeat(100)), Origin::Local, 2, limits);
        // Text counts twice (content + search index): 200 bytes each.
        assert_eq!(h.len(), 1);
        let r = h.add(Content::text("c".repeat(50)), Origin::Local, 3, limits);
        assert_eq!(r.evicted.len(), 1);
        assert!(h.total_bytes() <= 250);
    }

    #[test]
    fn expiry_spares_pinned() {
        let mut h = History::new();
        let old = h.add(Content::text("old"), Origin::Local, 0, L).id;
        let pinned = h.add(Content::text("pinned"), Origin::Local, 0, L).id;
        h.set_pinned(pinned, true);
        let now = 8 * DAY_MS;
        h.add(Content::text("new"), Origin::Local, now - DAY_MS, L);
        assert!(h.expire(now, 0).is_empty(), "0 days = keep forever");
        let gone = h.expire(now, 7);
        assert_eq!(gone.iter().map(|e| e.id).collect::<Vec<_>>(), [old]);
        assert_eq!(texts(&h), ["new", "pinned"]);
    }

    #[test]
    fn pin_delete_clear_touch() {
        let mut h = History::new();
        let a = h.add(Content::text("a"), Origin::Local, 1, L).id;
        let b = h.add(Content::text("b"), Origin::Local, 2, L).id;
        let c = h.add(Content::text("c"), Origin::Local, 3, L).id;
        assert!(h.touch(a, 4));
        assert_eq!(texts(&h), ["a", "c", "b"]);
        assert!(!h.touch(99, 5));
        assert!(h.set_pinned(b, true));
        assert!(!h.set_pinned(99, true));
        assert_eq!(h.remove(c).map(|e| e.id), Some(c));
        assert!(h.remove(c).is_none());
        let gone = h.clear_unpinned();
        assert_eq!(gone.len(), 1);
        assert_eq!(texts(&h), ["b"]);
    }

    #[test]
    fn search_is_arabic_aware_and_covers_files_and_images() {
        let mut h = History::new();
        let lim = Limits { max_items: 10, ..L };
        h.add(Content::text("فاتورة الشركة"), Origin::Local, 1, lim);
        h.add(Content::text("Meeting notes"), Origin::Local, 2, lim);
        h.add(
            Content::Files(vec![r"C:\Docs\Report.pdf".into()]),
            Origin::Local,
            3,
            lim,
        );
        h.add(
            Content::Image(ImageContent {
                width: 1920,
                height: 1080,
                png: Arc::new(vec![1, 2, 3]),
                thumb: None,
            }),
            Origin::Local,
            4,
            lim,
        );
        let found = |q: &str| {
            texts(&History {
                entries: h.search(q).into_iter().cloned().collect(),
                next_id: 0,
            })
        };
        assert_eq!(found("فاتوره"), ["فاتورة الشركة"]);
        assert_eq!(found("NOTES meeting"), ["Meeting notes"]);
        assert_eq!(found("report"), [r"C:\Docs\Report.pdf"]);
        assert_eq!(found("1920"), ["<img>"]);
        assert_eq!(found("").len(), 4);
        assert!(found("nothing").is_empty());
    }

    #[test]
    fn rebuild_from_entries_sorts_and_continues_ids() {
        let e1 = Entry::new(5, Content::text("a"), Origin::Local, 1, 10);
        let e2 = Entry::new(9, Content::text("b"), Origin::Local, 2, 20);
        let mut h = History::from_entries(vec![e1, e2]);
        assert_eq!(texts(&h), ["b", "a"]);
        let id = h.add(Content::text("c"), Origin::Local, 30, L).id;
        assert_eq!(id, 10);
    }

    #[test]
    fn empty_content() {
        assert!(Content::text("  \n").is_empty());
        assert!(Content::Files(vec![]).is_empty());
        assert!(!Content::text("x").is_empty());
    }
}
