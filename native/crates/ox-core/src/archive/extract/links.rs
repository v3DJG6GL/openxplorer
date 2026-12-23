// SPDX-License-Identifier: AGPL-3.0-only
//! Where the links of an archive lead (ARC-016), so that none is created
//! whose way leads through an item that is not there under the name the
//! link gives it: one that was left out, another link among them, or one
//! extracted under a new name.
//!
//! A link's way is walked through the archive's own paths as the
//! destination would follow it. A link on it is walked, and created or
//! left out, first, so leaving one out reaches every link that leads
//! through it, however long the chain. Each link is walked once and its
//! end remembered, so the time grows with the length of the targets.

use std::collections::{HashMap, HashSet};
use std::str::Split;

use super::plan::{ArchivePaths, LeftOutMemberReason, PathId, PathKind};
use super::rename::Renames;
use crate::archive::ArchiveError;

/// A link's place in the caller's list.
type LinkIndex = usize;

/// Where a link that was created ends: an item, `None` for the top of the
/// extracted folder.
type End = Option<PathId>;

/// The links of an archive, on their way to being created.
pub(super) struct LinkWalk<'a> {
    renames: &'a Renames,
    /// Every item that is not extracted.
    left_out: HashSet<PathId>,
    /// The links still to be walked.
    waiting: HashMap<PathId, LinkIndex>,
    /// Where each walked link ends; nowhere for a link that leads out of
    /// the archive's items or in a circle, and until its walk is over.
    ends: HashMap<PathId, Option<End>>,
}

/// A link being walked.
struct Walk<'a> {
    link: LinkIndex,
    id: PathId,
    /// The item reached so far; `None` once the way is lost.
    at: Option<End>,
    /// What is left of the target.
    rest: Split<'a, char>,
    /// The link the walk waits for, on the way at this item.
    through: Option<PathId>,
}

impl<'a> LinkWalk<'a> {
    /// The links with the ids `links`, in an archive with the items and new
    /// names of `renames`, of which `left_out` are not extracted.
    pub(super) fn new(
        renames: &'a Renames,
        left_out: HashSet<PathId>,
        links: impl Iterator<Item = PathId>,
    ) -> Self {
        Self {
            renames,
            left_out,
            waiting: links.enumerate().map(|(index, id)| (id, index)).collect(),
            ends: HashMap::new(),
        }
    }

    /// Walks every one of `links`, each its id and target, and lets
    /// `create` make it or leave it out: with the reason when its way leads
    /// through an item that is not there. `create` says whether the link
    /// now exists.
    ///
    /// # Errors
    ///
    /// The first error of `create`.
    pub(super) fn run(
        mut self,
        links: &'a [(PathId, String)],
        mut create: impl FnMut(LinkIndex, Option<LeftOutMemberReason>) -> Result<bool, ArchiveError>,
    ) -> Result<(), ArchiveError> {
        for (id, _) in links {
            let mut walks: Vec<Walk<'_>> = self.start(*id, links).into_iter().collect();
            while let Some(walk) = walks.last_mut() {
                let missing = match self.advance(walk) {
                    Step::Through(id) => {
                        walks.extend(self.start(id, links));
                        continue;
                    }
                    Step::Ended => None,
                    Step::Missing(reason) => Some(reason),
                };
                if create(walk.link, missing)? {
                    self.ends.insert(walk.id, walk.at);
                } else {
                    self.left_out.insert(walk.id);
                }
                walks.pop();
            }
        }
        Ok(())
    }

    /// The walk of the link `id`, unless it has begun before.
    fn start(&mut self, id: PathId, links: &'a [(PathId, String)]) -> Option<Walk<'a>> {
        let link = self.waiting.remove(&id)?;
        self.ends.insert(id, None);
        let target = &links[link].1;
        // An absolute target leads nowhere in the archive.
        let folder = (!target.starts_with('/')).then(|| self.paths().path(id).folder);
        Some(Walk {
            link,
            id,
            at: folder,
            rest: target.split('/'),
            through: None,
        })
    }

    /// Takes `walk` on to its end, or to a link that must be walked first.
    fn advance(&self, walk: &mut Walk<'_>) -> Step {
        while let Some(at) = walk.at {
            let id = if let Some(through) = walk.through.take() {
                through
            } else {
                match walk.rest.next() {
                    None => break,
                    Some("" | ".") => continue,
                    Some("..") => {
                        // Above the extracted folder the target is unsafe.
                        walk.at = at.map(|id| self.paths().path(id).folder);
                        continue;
                    }
                    Some(name) => {
                        let Some(id) = self.paths().find(at, name) else {
                            // A target the archive does not hold is a
                            // broken link already. It may come to lead to
                            // an item whose new name this happens to be,
                            // which is inside the folder too.
                            walk.at = None;
                            break;
                        };
                        id
                    }
                }
            };
            if self.waiting.contains_key(&id) {
                walk.through = Some(id);
                return Step::Through(id);
            }
            if self.left_out.contains(&id) {
                return Step::Missing(LeftOutMemberReason::LinkToLeftOutItem);
            }
            if self.renames.has_new_name(id) {
                return Step::Missing(LeftOutMemberReason::LinkToRenamedItem);
            }
            walk.at = match self.paths().path(id).kind {
                PathKind::Link => self.ends.get(&id).copied().flatten(),
                PathKind::File | PathKind::Folder => Some(Some(id)),
            };
        }
        Step::Ended
    }

    fn paths(&self) -> &'a ArchivePaths {
        self.renames.paths()
    }
}

/// How far a walk came.
enum Step {
    /// To a link that has not been walked yet.
    Through(PathId),
    /// To the end of the target, or as far as the archive's items go.
    Ended,
    /// To an item that is not there, for this reason.
    Missing(LeftOutMemberReason),
}
