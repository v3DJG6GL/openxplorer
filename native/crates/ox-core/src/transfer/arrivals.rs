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
//!
//! A move whose answer never came may have been made all the same, so its
//! item is recorded too, also where it replaces an old file. If it did not
//! arrive, the worst is that Replace refuses another item it could have
//! replaced. The journal says which moves were answered, as the check of a
//! resumed run must not take another program's item for one that arrived
//! ([`Arrivals::held`]).
//!
//! The transfer journal keeps the same record (OPS-038), one [`line`] for
//! each arrival, so a run resumed after a crash recognises what arrived
//! before it. A line names nothing: it holds digests of the addresses,
//! which are enough for that.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::sync::Arc;

use percent_encoding::percent_decode_str;

use super::cancellation::Cancellation;
use super::error::TransferError;
use super::journal::TransferJournal;
use super::names::name_taken;
use super::node::{ItemIdentity, Node};
use super::share_listing::upper_folded;
use super::types::TransferMode;
use crate::admin_copy::as_file_uri;

/// Before the [`line`] of a move whose answer is not there yet.
const UNSURE: &str = "?";

/// An address the run knows, or the digest of one an interrupted run knew.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Address {
    Known(String),
    Digest(u64),
}

impl Address {
    /// Whether this is `address`.
    fn is(&self, address: &str) -> bool {
        match self {
            Address::Known(known) => known == address,
            Address::Digest(known) => *known == digest(address),
        }
    }
}

/// An item a run put at its destination.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Arrival {
    /// Its address there.
    address: Address,
    /// The address of the item it was copied or moved from; `None` for one
    /// an interrupted move brought, whose original is gone.
    source: Option<Address>,
    /// Whether it is known to have arrived: `false` for one whose move an
    /// interrupted run asked for without getting an answer.
    is_sure: bool,
}

impl Arrival {
    /// Whether the item came from the one at the address `source`.
    fn came_from(&self, source: &str) -> bool {
        self.source.as_ref().is_some_and(|known| known.is(source))
    }
}

/// Whether an item is one that the run put there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    Yes,
    /// The run may have put it there, or it is somebody else's.
    Maybe,
    No,
}

/// The items a run put at its destination: files, links, and folders that
/// were not merged into one that was there. A clone shares them until one
/// more arrives: every engine of a resumed run starts with a clone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Arrivals {
    /// They, by the digest of the [`folded`] address.
    by_address: Arc<HashMap<u64, Vec<Arc<Arrival>>>>,
    /// They, by who they are, where the backend says.
    by_identity: Arc<HashMap<ItemIdentity, Vec<Arc<Arrival>>>>,
    /// The digests of the addresses of the items an interrupted run brought,
    /// also of those a move removed.
    brought: Arc<HashSet<u64>>,
    /// The address of the selected item on its way now, and the one it
    /// goes to.
    source: String,
    place: String,
    /// Keeps the record for a resumed run.
    journal: Option<TransferJournal>,
}

impl Arrivals {
    /// The arrivals an interrupted run left in `lines`, without those that
    /// say nothing sensible.
    pub(crate) fn read(lines: &str) -> Self {
        let mut arrivals = Self::default();
        let mut brought = HashSet::new();
        for line in lines.lines().filter_map(parse_line) {
            // An original that is still there after a move without an answer
            // was not moved.
            if line.arrival.is_sure {
                brought.insert(line.source);
            }
            arrivals.insert(line.folded, line.identity, line.arrival);
        }
        arrivals.brought = Arc::new(brought);
        arrivals
    }

    /// Records every further arrival in `journal` too.
    #[must_use]
    pub(crate) fn recorded_in(mut self, journal: TransferJournal) -> Self {
        self.journal = Some(journal);
        self
    }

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
        self.record(place, identity, true);
    }

    /// Remembers that the run asks for the move of an item, who is
    /// `identity`, to `place`, or that such a move failed: it may be there.
    /// Once the move was made, [`Self::add`] says so.
    pub(crate) fn add_unsure(&mut self, place: &dyn Node, identity: Option<ItemIdentity>) {
        self.record(place, identity, false);
    }

    /// [`Self::add_unsure`] for the journal alone, before a move that the
    /// place may not be able to make.
    pub(crate) fn record_unsure(&self, place: &dyn Node, identity: Option<ItemIdentity>) {
        self.write(&as_file_uri(&place.uri()), identity, false);
    }

    fn record(&mut self, place: &dyn Node, identity: Option<ItemIdentity>, is_sure: bool) {
        let address = as_file_uri(&place.uri());
        self.write(&address, identity, is_sure);
        let folded = digest(&folded(&address));
        let arrival = Arrival {
            source: Some(Address::Known(self.source_of(&address))),
            address: Address::Known(address),
            is_sure,
        };
        self.insert(folded, identity, arrival);
    }

    /// Writes the [`line`] of the item at `address` into the journal.
    fn write(&self, address: &str, identity: Option<ItemIdentity>, is_sure: bool) {
        if let Some(journal) = &self.journal {
            let digests = [address, &folded(address), &self.source_of(address)].map(digest);
            journal.arrived(|mode| line(digests, identity, mode, is_sure));
        }
    }

    /// Adds `arrival`, by the digest of its folded address and by who it is.
    fn insert(&mut self, folded: u64, identity: Option<ItemIdentity>, arrival: Arrival) {
        let arrival = Arc::new(arrival);
        // The answer to a move takes the place of the question.
        let push = |alike: &mut Vec<Arc<Arrival>>| {
            alike.pop_if(|last| !last.is_sure && last.address == arrival.address);
            alike.push(Arc::clone(&arrival));
        };
        if let Some(identity) = identity {
            push(Arc::make_mut(&mut self.by_identity).entry(identity).or_default());
        }
        push(Arc::make_mut(&mut self.by_address).entry(folded).or_default());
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
        self.held(place, identity, cancel) != Held::No
    }

    /// Whether the item at `place` is, or is inside, an arrival from another
    /// item than the one on its way: one who is `identity`, or one at that
    /// address, where a move that got no answer proves nothing.
    pub(crate) fn held(
        &self,
        place: &dyn Node,
        identity: Option<ItemIdentity>,
        cancel: &Cancellation,
    ) -> Held {
        let mut held = Held::No;
        if self.by_address.is_empty() {
            return held;
        }
        let address = as_file_uri(&place.uri());
        let source = self.source_of(&address);
        let same = identity.and_then(|identity| self.by_identity.get(&identity));
        let mut same = same.into_iter().flatten();
        if same.any(|arrival| !arrival.came_from(&source) && !are_hard_links(place, arrival, cancel)) {
            return Held::Yes;
        }
        let folded = folded(&address);
        let (mut address, mut source) = (folded.as_str(), source.as_str());
        let mut above = None;
        loop {
            let item = above.as_deref().unwrap_or(place);
            for arrival in self.by_address.get(&digest(address)).into_iter().flatten() {
                let counts = arrival.is_sure || held == Held::No;
                if counts && !arrival.came_from(source) && is_same_item(item, &arrival.address, cancel) {
                    if arrival.is_sure {
                        return Held::Yes;
                    }
                    held = Held::Maybe;
                }
            }
            let (Some((folder, _)), Some(parent)) = (address.rsplit_once('/'), item.parent()) else {
                return held;
            };
            address = folder;
            source = source.rsplit_once('/').map_or(source, |(folder, _)| folder);
            above = Some(parent);
        }
    }

    /// Whether an interrupted run brought the item at the address `source`,
    /// which is still there after a copy, or where a move was stopped before
    /// it removed the original.
    pub(crate) fn brought(&self, source: &str) -> bool {
        self.brought.contains(&digest(source))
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
    if arrival.address.is(&address) {
        return false;
    }
    let Some(arrived) = spelled(place, &arrival.address, cancel) else {
        return false;
    };
    folded(last_name(&address)) != folded(last_name(&arrived))
        && is_listed(place, cancel)
        && node_at(place, &arrived).is_some_and(|arrived| is_listed(arrived.as_ref(), cancel))
}

/// The address `known`; of a digest, the one that has it and is spelled
/// like that of `item` but for one name, of `item` or of a folder above.
/// `None` where none is listed, which proves nothing.
fn spelled(item: &dyn Node, known: &Address, cancel: &Cancellation) -> Option<String> {
    match known {
        Address::Known(address) => Some(address.clone()),
        Address::Digest(_) => {
            let address = as_file_uri(&item.uri());
            let mut above = address.as_str();
            let mut folder = item.parent()?;
            loop {
                let inside = &address[above.len()..];
                let children = folder.children(Some(cancel)).ok()?;
                let mut alike = children.iter().map(|child| as_file_uri(&child.uri()) + inside);
                if let Some(found) = alike.find(|address| known.is(address)) {
                    return Some(found);
                }
                above = above.rsplit_once('/')?.0;
                folder = folder.parent()?;
            }
        }
    }
}

/// Whether the item at `item` is the one at the address `arrived`, which
/// folds to the same. Where a name on the way is spelled differently, a
/// local item says who it is under either; elsewhere the two are one item
/// unless their folder lists both names.
fn is_same_item(item: &dyn Node, arrived: &Address, cancel: &Cancellation) -> bool {
    if arrived.is(&as_file_uri(&item.uri())) {
        return true;
    }
    let Some(arrived) = spelled(item, arrived, cancel) else {
        return true;
    };
    let Some(other) = node_at(item, &arrived) else {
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
        (Some(folder), Some((arrived_folder, _))) => is_same_item(
            folder.as_ref(),
            &Address::Known(arrived_folder.to_owned()),
            cancel,
        ),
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

/// The first eight bytes of the BLAKE3 digest of `address`.
fn digest(address: &str) -> u64 {
    let digest = blake3::hash(address.as_bytes());
    digest
        .as_bytes()
        .iter()
        .take(8)
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

/// The journal's line of an arrival: the digests of its address, of the
/// folded one and of its original's, and its device and inode, all in hex;
/// `-` for an unknown identity, and before the digest of an original that
/// is gone after a move. After [`UNSURE`], the line is of a move that was
/// asked for, whose original may still be there and go again; once it was
/// made, there is one without that mark too.
fn line(
    [address, folded, source]: [u64; 3],
    identity: Option<ItemIdentity>,
    mode: TransferMode,
    is_sure: bool,
) -> String {
    let (unsure, gone) = match (is_sure, mode) {
        (false, _) => (UNSURE, ""),
        (true, TransferMode::Move) => ("", "-"),
        (true, _) => ("", ""),
    };
    let identity = identity.map_or_else(
        || "-".to_owned(),
        |identity| format!("{:x}:{:x}", identity.device, identity.inode),
    );
    format!("{unsure}{address:016x} {folded:016x} {gone}{source:016x} {identity}\n")
}

/// What a [`line`] says.
struct Line {
    /// The digest of the folded address.
    folded: u64,
    /// The digest of the original's address.
    source: u64,
    identity: Option<ItemIdentity>,
    arrival: Arrival,
}

/// What `line` says; `None` when it is no [`line`].
fn parse_line(line: &str) -> Option<Line> {
    let hex = |digits: &str| u64::from_str_radix(digits, 16).ok();
    let unsure = line.strip_prefix(UNSURE);
    let mut fields = unsure.unwrap_or(line).split(' ');
    let (address, folded) = (hex(fields.next()?)?, hex(fields.next()?)?);
    let source = fields.next()?;
    let gone = source.strip_prefix('-');
    // The first version's line of a move names no original, and may be from
    // before the move was made.
    let is_named = source != "-";
    let source = if is_named { hex(gone.unwrap_or(source))? } else { 0 };
    let identity = match fields.next()? {
        "-" => None,
        identity => {
            let (device, inode) = identity.split_once(':')?;
            Some(ItemIdentity {
                device: hex(device)?,
                inode: hex(inode)?,
            })
        }
    };
    let arrival = Arrival {
        address: Address::Digest(address),
        // Another item at the address of one that is gone is not the one
        // that arrived.
        source: gone.is_none().then_some(Address::Digest(source)),
        is_sure: unsure.is_none() && is_named,
    };
    fields.next().is_none().then_some(Line {
        folded,
        source,
        identity,
        arrival,
    })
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
