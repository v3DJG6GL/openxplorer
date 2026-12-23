// SPDX-License-Identifier: AGPL-3.0-only
//! What a run put at its destination, which Replace never takes away
//! again (XFER-009): the user agreed to replace the item that was there
//! before the run, not another one they selected, whose original a move
//! has already removed.
//!
//! Two selected items may go to one name from different folders, or have
//! names only the destination takes for the same, as `A.txt` and `a.txt`
//! on a share. So the destination decides. A local item is known by its
//! identity. Otherwise names that some file system may take for the same
//! are compared first, which asks nobody; only two of them that are not
//! spelled alike cost a question about both, or on a share a listing of
//! their folder, which shows whether they are two items there.
//!
//! An item never stands in its own way: Try Again after a copy that
//! stopped half way replaces what the first attempt put there, whose
//! original is still in place.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::sync::Arc;

use percent_encoding::percent_decode_str;

use super::cancellation::Cancellation;
use super::error::TransferError;
use super::names::name_taken;
use super::node::{ItemIdentity, Node};
use super::share_listing::upper_folded;
use crate::admin_copy::as_file_uri;

/// An item a run put at its destination.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Arrival {
    /// Its address there.
    address: String,
    /// The address of the item it was copied or moved from.
    source: String,
}

/// The items a run put at its destination: files, links, and folders that
/// were not merged into one that was there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Arrivals {
    /// They, by [`folded`] address.
    by_address: HashMap<String, Vec<Arc<Arrival>>>,
    /// They, by who they are, where the backend says.
    by_identity: HashMap<ItemIdentity, Vec<Arc<Arrival>>>,
    /// The address of the selected item on its way now, and the one it
    /// goes to.
    source: String,
    place: String,
}

impl Arrivals {
    /// The selected item at the address `source` goes to `place` next.
    pub(crate) fn start_item(&mut self, source: &str, place: &dyn Node) {
        source.clone_into(&mut self.source);
        self.place = as_file_uri(&place.uri());
    }

    /// The address of what goes to `address`: the selected item on its
    /// way, or an entry inside it.
    fn source_of(&self, address: &str) -> String {
        let inside = address
            .strip_prefix(&self.place)
            .filter(|inside| inside.starts_with('/'))
            .unwrap_or_default();
        format!("{}{inside}", self.source)
    }

    /// Remembers that the run put an item at `place`, and who it is.
    pub(crate) fn add(&mut self, place: &dyn Node, identity: Option<ItemIdentity>) {
        let address = as_file_uri(&place.uri());
        let folded = folded(&address);
        let source = self.source_of(&address);
        let arrival = Arc::new(Arrival { address, source });
        if let Some(identity) = identity {
            let same = self.by_identity.entry(identity).or_default();
            same.push(Arc::clone(&arrival));
        }
        self.by_address.entry(folded).or_default().push(arrival);
    }

    /// Whether an item is at `place` that the run put there, or that is
    /// inside a folder it put there, from another item than the one on its
    /// way.
    pub(crate) fn holds(&self, place: &dyn Node, cancel: &Cancellation) -> bool {
        // No arrival on a share says who it is, so nobody is asked there.
        let identity = (!self.by_identity.is_empty())
            .then(|| place.info(Some(cancel)).ok()?.identity)
            .flatten();
        self.holds_known(place, identity, cancel) && place.exists(Some(cancel))
    }

    /// [`Self::holds`] for the item at `place`, who is `identity` where
    /// that is known.
    pub(crate) fn holds_known(
        &self,
        place: &dyn Node,
        identity: Option<ItemIdentity>,
        cancel: &Cancellation,
    ) -> bool {
        if self.by_address.is_empty() {
            return false;
        }
        let address = as_file_uri(&place.uri());
        let source = self.source_of(&address);
        let same = identity.and_then(|identity| self.by_identity.get(&identity));
        let mut same = same.into_iter().flatten();
        if same.any(|arrival| arrival.source != source && !are_hard_links(place, arrival, cancel)) {
            return true;
        }
        let folded = folded(&address);
        let (mut address, mut source) = (folded.as_str(), source.as_str());
        let mut above = None;
        loop {
            let item = above.as_deref().unwrap_or(place);
            let mut alike = self.by_address.get(address).into_iter().flatten();
            if alike.any(|arrival| arrival.source != source && is_same_item(item, &arrival.address, cancel)) {
                return true;
            }
            let (Some((folder, _)), Some(parent)) = (address.rsplit_once('/'), item.parent()) else {
                return false;
            };
            address = folder;
            source = source.rsplit_once('/').map_or(source, |(folder, _)| folder);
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

/// Whether the file at `place`, the same file as `arrival`, is another name
/// of it (a hard link) and no other way to say the same name, as the short
/// `REPORT~1.TXT` is: both names are listed. Two names that are alike count
/// as one.
fn are_hard_links(place: &dyn Node, arrival: &Arrival, cancel: &Cancellation) -> bool {
    let address = as_file_uri(&place.uri());
    folded(last_name(&address)) != folded(last_name(&arrival.address))
        && is_listed(place, cancel)
        && node_at(place, &arrival.address).is_some_and(|arrived| is_listed(arrived.as_ref(), cancel))
}

/// Whether the item at `item` is the one at the address `arrived`, which
/// folds to the same. Where a name on the way is spelled differently, a
/// local item says who it is under either; elsewhere the two are one item
/// unless their folder lists both names.
fn is_same_item(item: &dyn Node, arrived: &str, cancel: &Cancellation) -> bool {
    if as_file_uri(&item.uri()) == arrived {
        return true;
    }
    let Some(other) = node_at(item, arrived) else {
        return true;
    };
    if let Some(identity) = item.info(Some(cancel)).ok().and_then(|info| info.identity) {
        match other.info(Some(cancel)) {
            Ok(info) if info.identity.is_some() => return info.identity == Some(identity),
            Err(error) if error.is_not_found() => return false,
            _ => {}
        }
    }
    let differ = item.name() != other.name();
    if differ && is_listed(item, cancel) && is_listed(other.as_ref(), cancel) {
        return false;
    }
    match (item.parent(), arrived.rsplit_once('/')) {
        (Some(folder), Some((arrived_folder, _))) => is_same_item(folder.as_ref(), arrived_folder, cancel),
        _ => true,
    }
}

/// Whether the folder of `item` lists its name exactly as it is spelled. A
/// folder that cannot be listed proves nothing.
fn is_listed(item: &dyn Node, cancel: &Cancellation) -> bool {
    let children = item
        .parent()
        .and_then(|folder| folder.children(Some(cancel)).ok());
    let name = item.name();
    children.is_some_and(|children| children.iter().any(|child| child.name() == name))
}

/// The item at `address`, reached from `item` by the folders both share.
fn node_at(item: &dyn Node, address: &str) -> Option<Box<dyn Node>> {
    let (folder, name) = address.rsplit_once('/')?;
    let parent = item.parent()?;
    let parent = if as_file_uri(&parent.uri()).trim_end_matches('/') == folder {
        parent
    } else {
        node_at(parent.as_ref(), folder)?
    };
    let name = OsString::from_vec(percent_decode_str(name).collect());
    Some(parent.child(&name))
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
    let plain = glib::normalize(upper_folded(&decoded), glib::NormalizeMode::All);
    let names: Vec<&str> = plain
        .split('/')
        .map(|name| name.trim_end_matches(['.', ' ']))
        .collect();
    names.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gio_node::GioNode;

    /// parity: OPS-047, XFER-009
    #[test]
    fn an_item_written_as_administrator_is_the_one_the_user_sees() {
        let cancel = Cancellation::new();
        let [seen, elevated] = ["file:///data/plan.txt", "admin:///data/plan.txt"].map(GioNode::new);
        for (arrived, met) in [(&seen, &elevated), (&elevated, &seen)] {
            let mut arrivals = Arrivals::default();
            arrivals.start_item("file:///one/plan.txt", arrived);
            arrivals.add(arrived, None);
            arrivals.start_item("file:///two/plan.txt", met);
            assert!(arrivals.holds_known(met, None, &cancel));
            // Try Again as administrator is about the same item.
            arrivals.start_item("file:///one/plan.txt", met);
            assert!(!arrivals.holds_known(met, None, &cancel));
        }
    }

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
