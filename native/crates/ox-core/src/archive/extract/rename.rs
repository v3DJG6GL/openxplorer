// SPDX-License-Identifier: AGPL-3.0-only
//! New names for members the destination cannot store under their own
//! (ARC-014, ARC-015), given before anything is written:
//!
//! - A name with a character, an end or a device name the destination does
//!   not take is changed as copying changes it ([`storable_name`]):
//!   `dir\.name` becomes `dir_.name`.
//! - Of two names in one folder that the destination would read as the
//!   same, the later one gets a number as "Keep both" gives it
//!   ([`kept_both_name`]): `readme (2)`. An extraction into an existing
//!   folder numbers such names on Linux's own file systems too: its items
//!   are merged into folders already there, and one of those may ignore
//!   case or be a mounted share, where the second name would find the
//!   first.
//!
//! Every name that can stay is given out first, wherever the archive lists
//! it, so a new name never takes one that belongs to another member. A
//! folder is renamed once, for everything below it. The same archive always
//! gets the same names.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;

use super::plan::{check_segment, ArchivePaths, NameRules, PathId, PathKey, PathKind};
use crate::archive::ArchiveError;
use crate::location::{fitted_name, kept_both_name, ItemKind};
use crate::transfer::{storable_name, Cancellation};

/// An item extracted under another name than the archive gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedMember {
    /// Its path in the archive: `profile/dir\.name`.
    pub name: String,
    /// Its path in the extracted folder: `profile/dir_.name`. A top folder
    /// lifted out of it (ARC-025) still starts it, under the name it got.
    pub new_path: String,
}

impl RenamedMember {
    /// Its name in the extracted folder: `dir_.name`.
    pub fn new_name(&self) -> &str {
        self.new_path.rsplit('/').next().unwrap_or_default()
    }
}

/// The new names of one extraction; none on a destination that stores
/// every name of the archive.
#[derive(Debug, Default)]
pub(super) struct Renames {
    /// The archive's paths, by the archive's own names.
    paths: ArchivePaths,
    /// The items that get a new name, in the order the archive first
    /// mentions them.
    new_names: BTreeMap<PathId, String>,
}

impl Renames {
    /// The new names `paths` need on a destination with the rules `names`,
    /// or in a folder there that already exists (`into_existing`). The
    /// members `left_out` are not created, so they need and take no
    /// name.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::Cancelled`], or the refusal of a new name that is no
    /// safe name after all.
    pub(super) fn new(
        paths: ArchivePaths,
        left_out: &HashSet<PathId>,
        names: NameRules,
        into_existing: bool,
        cancel: &Cancellation,
    ) -> Result<Self, ArchiveError> {
        if names == NameRules::Linux && !into_existing {
            return Ok(Self {
                paths,
                new_names: BTreeMap::new(),
            });
        }
        let mut given = GivenNames::default();
        let mut waiting = Vec::new();
        for (id, path) in paths.iter().filter(|(id, _)| !left_out.contains(id)) {
            cancel.check()?;
            let kind = match path.kind {
                PathKind::Folder => ItemKind::Folder,
                PathKind::File | PathKind::Link => ItemKind::File,
            };
            let storable = storable_segment(&path.segment, kind, names)?;
            if storable != path.segment || !given.take(path.folder, &storable) {
                waiting.push((id, path.folder, storable, kind));
            }
        }
        let mut new_names = BTreeMap::new();
        for (id, folder, storable, kind) in waiting {
            cancel.check()?;
            let new_name = if given.take(folder, &storable) {
                storable
            } else {
                given.numbered(folder, &storable, kind)?
            };
            check_segment(&new_name, names)?;
            new_names.insert(id, new_name);
        }
        Ok(Self { paths, new_names })
    }

    /// Gives the items along the archive path `segments` their new names.
    pub(super) fn apply(&self, segments: &mut [String]) {
        if self.new_names.is_empty() {
            return;
        }
        let mut folder = None;
        for segment in segments {
            folder = self.paths.find(folder, segment);
            if let Some(new_name) = folder.and_then(|id| self.new_names.get(&id)) {
                segment.clone_from(new_name);
            }
        }
    }

    /// The archive's paths, by the archive's own names.
    pub(super) fn paths(&self) -> &ArchivePaths {
        &self.paths
    }

    /// Whether the item `id` is extracted under a new name.
    pub(super) fn has_new_name(&self, id: PathId) -> bool {
        self.new_names.contains_key(&id)
    }

    /// Forgets the new name of the link with the archive path `link`, which
    /// was left out while unpacking.
    pub(super) fn leave_out(&mut self, link: &str) {
        if let Some(id) = self.id_of(link) {
            self.new_names.remove(&id);
        }
    }

    /// The renamed items themselves, not what is below a renamed folder.
    pub(super) fn list(&self) -> Vec<RenamedMember> {
        self.new_names
            .keys()
            .map(|id| RenamedMember {
                name: self.paths.full_name(*id, |_, segment| segment),
                new_path: self.paths.full_name(*id, |id, segment| {
                    self.new_names.get(&id).map_or(segment, String::as_str)
                }),
            })
            .collect()
    }

    /// The item with the archive path `name`.
    pub(super) fn id_of(&self, name: &str) -> Option<PathId> {
        let mut segments = name.trim_end_matches('/').split('/');
        segments.try_fold(None, |folder, segment| self.paths.find(folder, segment).map(Some))?
    }
}

/// `segment` as a destination with the rules `names` can store it:
/// unchanged where it can already, else as [`storable_name`] makes it. The
/// `_` that adds before a device name may need room, so a name at the
/// limit is shortened before its extension.
fn storable_segment(segment: &str, kind: ItemKind, names: NameRules) -> Result<String, ArchiveError> {
    // Only a destination known to forbid `*`, `?` and the like loses them.
    if names != NameRules::Windows && check_segment(segment, names).is_ok() {
        return Ok(segment.to_owned());
    }
    // `fitted_name` takes no backslash, which becomes `_` in any case.
    let storable = fitted_name(&segment.replace('\\', "_"), kind, |name| {
        storable_name(OsStr::new(name)).to_string_lossy().into_owned()
    })?;
    Ok(storable)
}

/// The names given out so far, folder by folder, as the destination
/// compares them.
#[derive(Default)]
struct GivenNames {
    taken: HashSet<PathKey>,
    /// The next number to try for a name, by the form it has with a number
    /// of that many digits. An archive of many equal names would otherwise
    /// try every number again for each.
    next_numbers: HashMap<PathKey, u32>,
}

impl GivenNames {
    /// Gives out `name` in `folder`; false when it is taken there.
    fn take(&mut self, folder: Option<PathId>, name: &str) -> bool {
        self.taken.insert(PathKey::shared(folder, name))
    }

    /// Gives out the first free of `name (2)`, `name (3)`, … in `folder`.
    fn numbered(
        &mut self,
        folder: Option<PathId>,
        name: &str,
        kind: ItemKind,
    ) -> Result<String, ArchiveError> {
        // `kept_both_name` takes no backslash, which only a name on a Linux
        // disk still has here.
        let name = &name.replace('\\', "_");
        // An extension that leaves no room for the number is cut like the
        // rest of the name.
        let with_number = |number| {
            kept_both_name(name, number, kind).or_else(|_| kept_both_name(name, number, ItemKind::Folder))
        };
        let (mut first, mut beyond) = (2, 10);
        loop {
            let form = PathKey::shared(folder, &with_number(first)?);
            let next = self.next_numbers.get(&form).copied().unwrap_or(first);
            for number in next..beyond {
                let candidate = with_number(number)?;
                if self.take(folder, &candidate) {
                    self.next_numbers.insert(form, number + 1);
                    return Ok(candidate);
                }
            }
            self.next_numbers.insert(form, beyond);
            (first, beyond) = (beyond, beyond * 10);
        }
    }
}
