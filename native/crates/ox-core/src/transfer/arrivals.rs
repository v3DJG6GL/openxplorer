// SPDX-License-Identifier: AGPL-3.0-only
//! What a run put at its destination, which Replace never takes away
//! again (XFER-009): the user agreed to replace the item that was there
//! before the run, not another one they selected, whose original a move
//! has already removed.
//!
//! Two selected items may go to one name from different folders, or have
//! names only the destination takes for the same, as `A.txt` and `a.txt`
//! on a share. So the destination decides: a local item is known by its
//! identity, whatever it is called. Elsewhere names that some file system
//! may take for the same are compared first, which asks nobody, and only
//! two of them that are not spelled alike cost a listing of their folder,
//! which shows whether they are two items there.

use std::collections::{HashMap, HashSet};

use percent_encoding::percent_decode_str;

use super::cancellation::Cancellation;
use super::error::TransferError;
use super::names::name_taken;
use super::node::{ItemIdentity, Node};

/// The items a run put at its destination: files, links, and folders that
/// were not merged into one that was there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Arrivals {
    /// Their addresses, by [`folded`] address.
    addresses: HashMap<String, Vec<String>>,
    /// Who they are, where the backend says.
    identities: HashSet<ItemIdentity>,
}

impl Arrivals {
    /// Remembers that the run put an item at `place`, and who it is.
    pub(crate) fn add(&mut self, place: &dyn Node, identity: Option<ItemIdentity>) {
        let address = address_of(place);
        self.addresses.entry(folded(&address)).or_default().push(address);
        self.identities.extend(identity);
    }

    /// Whether the item at `place`, who is `identity` where that is known,
    /// is one the run put there, or is inside a folder it put there.
    pub(crate) fn holds(
        &self,
        place: &dyn Node,
        identity: Option<ItemIdentity>,
        cancel: &Cancellation,
    ) -> bool {
        if identity.is_some_and(|identity| self.identities.contains(&identity)) {
            return true;
        }
        if self.addresses.is_empty() {
            return false;
        }
        let folded = folded(&address_of(place));
        let mut address = folded.as_str();
        let mut above = None;
        loop {
            let item = above.as_deref().unwrap_or(place);
            let mut alike = self.addresses.get(address).into_iter().flatten();
            if alike.any(|arrived| is_same_item(item, arrived, cancel)) {
                return true;
            }
            let (Some((folder, _)), Some(parent)) = (address.rsplit_once('/'), item.parent()) else {
                return false;
            };
            address = folder;
            above = Some(parent);
        }
    }

    /// The refusal to replace the item at `place`, one of these. It is no
    /// [`TransferError::Exists`], which is only told: this one is asked
    /// about like any failed item.
    pub(crate) fn refusal(place: &dyn Node) -> TransferError {
        TransferError::failed(name_taken(place).to_string())
    }
}

/// Whether the item at `item` is the one at the address `arrived`, which
/// folds to the same: where a name on the way is spelled differently, the
/// two are one item unless their folder lists both names.
fn is_same_item(item: &dyn Node, arrived: &str, cancel: &Cancellation) -> bool {
    let mut arrived = arrived;
    let mut above = None;
    loop {
        let item = above.as_deref().unwrap_or(item);
        let address = address_of(item);
        if address == arrived {
            return true;
        }
        let (Some(parent), Some((folder, arrived_name))) = (item.parent(), arrived.rsplit_once('/')) else {
            return true;
        };
        let name = last_name(&address);
        if name != arrived_name {
            // A folder that cannot be listed proves nothing.
            let listed: HashSet<String> = parent
                .children(Some(cancel))
                .unwrap_or_default()
                .iter()
                .map(|child| last_name(&child.uri()).to_owned())
                .collect();
            if listed.contains(name) && listed.contains(arrived_name) {
                return false;
            }
        }
        arrived = folder;
        above = Some(parent);
    }
}

/// The address of `item`, the same whether it is written as the user or as
/// administrator (OPS-047).
fn address_of(item: &dyn Node) -> String {
    let uri = item.uri();
    match uri.strip_prefix("admin://") {
        Some(path) => format!("file://{path}"),
        None => uri,
    }
}

/// The last name in `address`, as it is written there.
fn last_name(address: &str) -> &str {
    address.rsplit('/').next().unwrap_or_default()
}

/// `address` with every name in a form that is the same for all names some
/// file system may take for one: without case, without the ways Unicode
/// can write a character, and without the dots and spaces Windows drops at
/// the end.
fn folded(address: &str) -> String {
    let decoded = percent_decode_str(address).decode_utf8_lossy();
    let caseless = glib::casefold(decoded.to_uppercase());
    let plain = glib::normalize(&caseless, glib::NormalizeMode::All);
    let names: Vec<&str> = plain
        .split('/')
        .map(|name| name.trim_end_matches(['.', ' ']))
        .collect();
    names.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_some_file_system_takes_for_one_fold_to_the_same() {
        for (first, second) in [
            ("smb://nas/a/PLAN.txt", "smb://nas/A/plan.TXT"),
            ("file:///a/%C3%89t%C3%A9", "file:///a/e%CC%81te%CC%81"),
            ("file:///a/Stra%C3%9Fe", "file:///a/STRASSE"),
            ("file:///a/%C4%B1n", "file:///a/In"),
            ("smb://nas/a./b", "smb://nas/a/b%20"),
        ] {
            assert_eq!(folded(first), folded(second));
        }
        assert_ne!(folded("file:///a/plan.txt"), folded("file:///a/plan2.txt"));
        assert_ne!(folded("file:///a/b"), folded("file:///ab"));
    }
}
