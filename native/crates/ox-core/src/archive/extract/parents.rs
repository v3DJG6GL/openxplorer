// SPDX-License-Identifier: AGPL-3.0-only
//! The missing folders above the new folder, for a path the user typed
//! (ARC-011): an extraction creates them and, when it fails, takes away
//! those it created.
//!
//! Another extraction may have created the same folders and take them away
//! while this one still checks its archive, so they are looked for once
//! more right before anything is written.

use crate::archive::ArchiveError;
use crate::transfer::{Cancellation, Node, TransferError};

/// The folders an extraction created, each after its parent.
#[derive(Default)]
pub(super) struct MadeParents(Vec<Box<dyn Node>>);

impl MadeParents {
    /// Creates `folder` and its missing parents; an existing one is fine.
    ///
    /// # Errors
    ///
    /// The backend's error; the folders created before it are still there
    /// for [`Self::remove`].
    pub(super) fn make(&mut self, folder: Box<dyn Node>, cancel: &Cancellation) -> Result<(), ArchiveError> {
        let mut missing = Vec::new();
        let mut next = Some(folder);
        while let Some(folder) = next.filter(|folder| !folder.exists(Some(cancel))) {
            next = folder.parent();
            missing.push(folder);
        }
        while let Some(folder) = missing.pop() {
            match folder.create_directory(Some(cancel)) {
                Ok(()) => self.0.push(folder),
                Err(TransferError::Exists(_)) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Takes the folders created away again, when nothing was extracted
    /// into them. One that holds anything stays, with its parents, and so
    /// does whatever has taken a folder's place, such as a link.
    pub(super) fn remove(self) {
        for folder in self.0.into_iter().rev() {
            // A device may delete a folder with everything in it. Only a
            // folder lists its items, not a link to one.
            let is_empty = folder.children(None).is_ok_and(|children| children.is_empty());
            if !is_empty || folder.delete().is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::gio_node::GioNode;
    use crate::test_support::RemoteStage;

    fn made_in(root: &Path, folder: &str) -> MadeParents {
        let uri = crate::location::file_uri(&root.join(folder));
        let mut made = MadeParents::default();
        made.make(Box::new(GioNode::new(&uri)), &Cancellation::new())
            .expect("created");
        made
    }

    /// Only the folders created are taken away.
    ///
    /// parity: ARC-011, ARC-013
    #[test]
    fn the_folders_created_are_taken_away_and_no_others() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("Charts")).unwrap();

        let made = made_in(root.path(), "Charts/2026/Spring");
        let was_made = root.path().join("Charts/2026/Spring").is_dir();
        made.remove();

        assert!(was_made);
        assert!(root.path().join("Charts").is_dir());
        assert!(!root.path().join("Charts/2026").exists());
    }

    /// A folder something was put into meanwhile stays, with its parents,
    /// and so does a link put in a folder's place, wherever it leads.
    ///
    /// parity: ARC-011, ARC-013
    #[test]
    fn what_the_user_put_there_meanwhile_stays() {
        let root = tempfile::tempdir().unwrap();
        let made = made_in(root.path(), "Charts/2026/Spring");
        fs::write(root.path().join("Charts/2026/notes.txt"), "tide").unwrap();
        made.remove();
        assert!(!root.path().join("Charts/2026/Spring").exists());
        assert!(root.path().join("Charts/2026/notes.txt").exists());

        let made = made_in(root.path(), "Maps/2026");
        fs::create_dir(root.path().join("elsewhere")).unwrap();
        fs::remove_dir(root.path().join("Maps/2026")).unwrap();
        std::os::unix::fs::symlink("../elsewhere", root.path().join("Maps/2026")).unwrap();
        made.remove();
        assert!(root.path().join("Maps/2026").is_symlink());
    }

    /// A device may delete a folder with everything in it, so one that
    /// holds anything is never asked to.
    ///
    /// parity: ARC-013
    #[test]
    fn a_folder_that_holds_anything_is_never_deleted() {
        let item = RemoteStage::on_share("notes.txt", true);
        let share = item.parent().expect("the folder it is in");

        // Deleting it would panic.
        MadeParents(vec![share]).remove();
    }
}
