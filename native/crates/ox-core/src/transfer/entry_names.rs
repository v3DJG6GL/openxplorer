// SPDX-License-Identifier: AGPL-3.0-only
//! The names the entries of one folder get in the staging folder a copy
//! builds (XFER-002, XFER-028).
//!
//! A Linux folder can hold `README` and `readme`; a share, a Windows file
//! system or a Linux folder that ignores case takes the two for one name.
//! The same happens to `a:b`, stored as `a_b`, beside an `a_b`. Neither is
//! overwritten, merged or left out: the later one gets a number, as "Keep
//! both" gives it ([`kept_both_name`]): `readme (2)`.
//!
//! - The destination decides what is one name: an entry is numbered when
//!   its name is refused as taken, so servers and file systems may compare
//!   names as they like. Comparing them here ([`share_key`]) only saves
//!   requests and keeps the better name for the right entry.
//! - A name that needs no change goes to the entry that has it, wherever
//!   the folder lists it: `a:b` becomes `a_b (2)` when there is an `a_b`,
//!   and no number is given that another entry has in its own name.
//! - Only the names of this copy's own entries lead to a number. An item
//!   that something else put into the staging folder stops the folder.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};

use crate::location::{kept_both_name, share_key, ItemKind};

/// The names of one folder's entries: their own, and what is known of
/// those in the staging folder.
#[derive(Debug, Default)]
pub(crate) struct EntryNames {
    /// The entries' names in the folder that is copied.
    own: Vec<OsString>,
    /// The keys of `own`, once they are needed: in most folders no two
    /// names meet.
    own_keys: Option<HashSet<String>>,
    /// The keys of names known to be taken in the staging folder: those
    /// refused, and those of entries stored under another than their own.
    taken: HashSet<String>,
    /// The last number given to each name, by its key: all lower ones are
    /// taken, so thousands of items of one name need not try them again.
    numbers: HashMap<(String, ItemKind), u32>,
    /// How many items this copy has in the staging folder.
    stored: usize,
    /// The names of the entries there, whose keys join `stored_keys` once
    /// they are needed.
    stored_names: Vec<OsString>,
    stored_keys: HashSet<String>,
    /// How many names were refused for the entry being copied.
    refused: usize,
}

impl EntryNames {
    /// The names for the entries of a folder that are called `own` there.
    pub(crate) fn new(own: impl Iterator<Item = OsString>) -> Self {
        Self {
            own: own.collect(),
            ..Self::default()
        }
    }

    /// Adds the entries called `own` of a folder that is merged into the
    /// same one.
    pub(crate) fn add(&mut self, own: impl Iterator<Item = OsString>) {
        self.own.extend(own);
        self.own_keys = None;
    }

    /// Whether `name` is that of an entry this copy stored, as a
    /// destination that ignores case compares it.
    pub(crate) fn has_stored(&mut self, name: &OsStr) -> bool {
        let new = self.stored_names.drain(..);
        self.stored_keys.extend(new.map(|name| key_of(&name)));
        self.stored_keys.contains(&key_of(name))
    }

    /// The name to store the entry `own` of kind `kind` under, which the
    /// destination can store as `storable`: that one, or with a number when
    /// it is known to be taken or another entry's own. `None` when a number
    /// is needed and cannot be added, as to a name that is not valid UTF-8.
    pub(crate) fn name_for(&mut self, own: &OsStr, storable: OsString, kind: ItemKind) -> Option<OsString> {
        let keeps_its_name = storable == own;
        if keeps_its_name && self.taken.is_empty() {
            return Some(storable);
        }
        let key = key_of(&storable);
        if !self.taken.contains(&key) && (keeps_its_name || !self.is_own(&key)) {
            return Some(storable);
        }
        let name = storable.to_str()?;
        let first = self.numbers.get(&(key.clone(), kind)).copied().unwrap_or(2);
        // Ends: there are more numbers than names to avoid.
        for number in first.. {
            let candidate = numbered(name, number, kind)?;
            let candidate_key = share_key(&candidate);
            if !self.taken.contains(&candidate_key) && !self.is_own(&candidate_key) {
                self.numbers.insert((key, kind), number);
                return Some(candidate.into());
            }
        }
        None
    }

    /// Where each entry is in the folder that is copied, by its own name as
    /// messages show it.
    pub(crate) fn places(&self) -> HashMap<Cow<'_, str>, usize> {
        let shown = self.own.iter().map(|name| name.to_string_lossy());
        shown.zip(0..).collect()
    }

    /// Whether `key` is that of an entry's own name.
    fn is_own(&mut self, key: &str) -> bool {
        let own = &self.own;
        self.own_keys
            .get_or_insert_with(|| own.iter().map(|name| key_of(name)).collect())
            .contains(key)
    }

    /// Whether the name just refused can only be taken by an entry of this
    /// copy, when the staging folder lists `listed` items: it holds no more
    /// than this copy stored there, and, so that this ends whatever the
    /// destination answers, enough of them to have taken every name refused
    /// for this entry.
    pub(crate) fn is_taken_by_an_entry(&self, listed: usize) -> bool {
        listed <= self.stored && self.refused < listed
    }

    /// Avoids `name`, which the destination refused as taken.
    pub(crate) fn refuse(&mut self, name: &OsStr) {
        self.refused += 1;
        self.taken.insert(key_of(name));
    }

    /// Starts the next entry.
    pub(crate) fn start_entry(&mut self) {
        self.refused = 0;
    }

    /// Counts the entry `own`, which is stored as `name`.
    pub(crate) fn store(&mut self, own: &OsStr, name: &OsStr) {
        self.stored += 1;
        self.stored_names.push(name.to_owned());
        if own != name {
            self.taken.insert(key_of(name));
        }
    }

    /// Counts what an entry that failed left behind.
    pub(crate) fn store_part(&mut self) {
        self.stored += 1;
    }

    /// Uncounts what an entry that failed left behind, once it is removed.
    pub(crate) fn remove_part(&mut self) {
        self.stored = self.stored.saturating_sub(1);
    }
}

/// `name` as a destination may compare it ([`share_key`]).
fn key_of(name: &OsStr) -> String {
    share_key(&name.to_string_lossy())
}

/// `name` with `number` as [`kept_both_name`] adds it. An extension that
/// leaves no room for the number is cut like the rest of the name.
fn numbered(name: &str, number: u32, kind: ItemKind) -> Option<String> {
    kept_both_name(name, number, kind)
        .or_else(|_| kept_both_name(name, number, ItemKind::Folder))
        .ok()
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    /// The names for a folder that holds `own`.
    fn names(own: &[&str]) -> EntryNames {
        EntryNames::new(own.iter().map(Into::into))
    }

    /// The name `names` gives the file `own`, stored as `storable`.
    fn given(names: &mut EntryNames, own: &str, storable: &str) -> String {
        let name = names.name_for(own.as_ref(), storable.into(), ItemKind::File);
        name.expect("a name").into_string().expect("UTF-8")
    }

    /// parity: XFER-002
    #[test]
    fn a_refused_name_gets_the_first_number_no_entry_has() {
        let mut names = names(&["README", "readme", "Readme", "ReadMe (2)"]);
        assert_eq!(given(&mut names, "readme", "readme"), "readme");
        names.refuse("readme".as_ref());
        assert_eq!(given(&mut names, "readme", "readme"), "readme (3)");
        names.store("readme".as_ref(), "readme (3)".as_ref());
        assert_eq!(given(&mut names, "Readme", "Readme"), "Readme (4)");
        assert_eq!(given(&mut names, "ReadMe (2)", "ReadMe (2)"), "ReadMe (2)");
        assert_eq!(given(&mut names, "other", "other"), "other");
    }

    /// parity: XFER-028
    #[test]
    fn a_name_made_storable_never_takes_another_entrys_own() {
        let mut names = names(&["a:b.txt", "A_B.txt", "a?b.txt", "c:d"]);
        assert_eq!(given(&mut names, "a:b.txt", "a_b.txt"), "a_b (2).txt");
        names.store("a:b.txt".as_ref(), "a_b (2).txt".as_ref());
        assert_eq!(given(&mut names, "a?b.txt", "a_b.txt"), "a_b (3).txt");
        assert_eq!(given(&mut names, "A_B.txt", "A_B.txt"), "A_B.txt");
        assert_eq!(given(&mut names, "c:d", "c_d"), "c_d");
    }

    /// parity: XFER-028, OPS-026
    #[test]
    fn the_names_of_a_second_merged_folder_count_too() {
        let mut names = names(&["a:b"]);
        assert_eq!(given(&mut names, "a:b", "a_b"), "a_b");
        names.add(["a?c", "A_C"].map(OsString::from).into_iter());
        assert_eq!(given(&mut names, "a?c", "a_c"), "a_c (2)");
    }

    /// Thousands of selected items may have one name, such as `cover.jpg`:
    /// each gets the next number without trying all the lower ones, and one
    /// whose copy failed leaves its number to the next.
    ///
    /// parity: XFER-002
    #[test]
    fn thousands_of_items_of_one_name_get_the_next_number_at_once() {
        let mut names = names(&["a.txt"]);
        names.refuse("a.txt".as_ref());
        let start = std::time::Instant::now();
        for number in 2..10_000 {
            let name = format!("a ({number}).txt");
            assert_eq!(given(&mut names, "a.txt", "a.txt"), name);
            assert_eq!(given(&mut names, "a.txt", "a.txt"), name, "not stored yet");
            names.store("a.txt".as_ref(), name.as_ref());
        }
        // Trying each lower number again takes minutes.
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        let folder = names.name_for("a.txt".as_ref(), "a.txt".into(), ItemKind::Folder);
        assert_eq!(folder, Some("a.txt (2)".into()));
    }

    /// parity: XFER-002
    #[test]
    fn numbers_fit_255_bytes_and_need_a_name_that_is_text() {
        let mut names = EntryNames::default();
        for (name, kind, expected) in [
            (
                format!("{}.txt", "é".repeat(125)),
                ItemKind::File,
                format!("{} (2).txt", "é".repeat(123)),
            ),
            (
                format!("a.{}", "x".repeat(253)),
                ItemKind::File,
                format!("a.{} (2)", "x".repeat(249)),
            ),
            (
                format!("{}.v1", "d".repeat(252)),
                ItemKind::Folder,
                format!("{} (2)", "d".repeat(251)),
            ),
        ] {
            let name = OsString::from(name);
            names.refuse(&name);
            let numbered = names.name_for(&name, name.clone(), kind).expect("a name");
            assert_eq!(numbered, *expected);
            assert!(numbered.len() <= 255);
        }
        let latin1 = OsStr::from_bytes(b"caf\xe9");
        names.refuse(latin1);
        assert_eq!(names.name_for(latin1, latin1.to_owned(), ItemKind::File), None);
    }

    /// An item nobody here stored, or a destination that refuses every
    /// name, is never a reason for another number.
    ///
    /// parity: XFER-002
    #[test]
    fn only_as_many_names_are_taken_as_this_copy_stored() {
        let mut names = names(&["A", "a"]);
        assert!(!names.is_taken_by_an_entry(0) && !names.is_taken_by_an_entry(1));
        names.store("A".as_ref(), "A".as_ref());
        assert!(names.is_taken_by_an_entry(1));
        assert!(!names.is_taken_by_an_entry(2), "a stranger's item");
        names.refuse("a".as_ref());
        assert!(!names.is_taken_by_an_entry(1), "one item has one name");
        names.start_entry();
        assert!(
            names.is_taken_by_an_entry(1),
            "the next entry was not refused yet"
        );
        names.store_part();
        assert!(names.is_taken_by_an_entry(2));
        names.remove_part();
        assert!(!names.is_taken_by_an_entry(2));
    }
}
