// SPDX-License-Identifier: AGPL-3.0-only
//! A destination that writes over an item whose name differs only in case,
//! as `GVfs` makes it on an FTP server without `SIZE` and on a phone: it
//! looks a name up by its exact spelling, then uploads.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use ox_core::transfer::{
    Cancellation, FilesystemInfo, ItemIdentity, NameLookup, Node, NodeInfo, NodeKind, TransferError,
};

use super::local::{self, LocalNode, Provider};

/// What the destination is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An FTP server that ignores case.
    Server,
    /// An FTP server that keeps both names, as on Linux.
    LinuxServer,
    /// [`Kind::Server`], which stores every name in capitals.
    ShoutingServer,
    /// [`Kind::Server`], which says yes to making a folder it has.
    AgreeingServer,
    /// A phone, which ignores case.
    Phone,
}

/// Answers a request, named after the [`Provider`] method, about an item
/// at the destination with an error.
pub type Trouble = Box<dyn Fn(&'static str, &Path) -> Option<TransferError> + Send + Sync>;

/// The destination at `root`.
pub struct Overwriting {
    root: PathBuf,
    kind: Kind,
    /// Lists `a.txt` before `A.txt`.
    lower_first: bool,
    trouble: Trouble,
    /// What a phone lists beside what is on its storage: the names whose
    /// file is another's, or that it refused.
    ghosts: Mutex<BTreeSet<PathBuf>>,
    /// Every request about an item at the destination, in order.
    requests: Mutex<Vec<(&'static str, PathBuf)>>,
    /// The bytes free there.
    free: AtomicU64,
}

impl Overwriting {
    pub fn new(root: &Path, kind: Kind, lower_first: bool, trouble: Trouble) -> Self {
        Self {
            root: root.to_path_buf(),
            kind,
            lower_first,
            trouble,
            ghosts: Mutex::default(),
            requests: Mutex::default(),
            free: AtomicU64::new(1 << 40),
        }
    }

    /// Leaves `bytes` free.
    pub fn set_free(&self, bytes: u64) {
        self.free.store(bytes, Ordering::SeqCst);
    }

    /// The paths asked about with `request`.
    pub fn requests(&self, request: &str) -> Vec<PathBuf> {
        let requests = self.requests.lock().unwrap();
        let asked = requests.iter().filter(|(kind, _)| *kind == request);
        asked.map(|(_, path)| path.clone()).collect()
    }

    /// What a phone lists that is not on its storage under that name.
    pub fn ghosts(&self) -> Vec<PathBuf> {
        self.ghosts.lock().unwrap().iter().cloned().collect()
    }

    fn is_inside(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    /// Records `request` about `node`, which may go wrong.
    fn ask(&self, request: &'static str, node: &LocalNode) -> Result<(), TransferError> {
        let path = node.local_path();
        if !self.is_inside(path) {
            return Ok(());
        }
        self.requests.lock().unwrap().push((request, path.to_path_buf()));
        (self.trouble)(request, path).map_or(Ok(()), Err)
    }

    /// `node`'s item as the storage finds it.
    fn stored(&self, node: &LocalNode) -> LocalNode {
        if self.kind == Kind::LinuxServer || !self.is_inside(node.local_path()) {
            return node.clone();
        }
        let found = node.at(local::path_ignoring_case(&self.root, node.local_path()));
        if self.kind == Kind::ShoutingServer && !found.local_exists() {
            let name = found.name().to_string_lossy().to_uppercase();
            return found.at(found.local_path().with_file_name(name));
        }
        found
    }

    /// `node` under its folder as the storage spells it.
    fn place(&self, node: &LocalNode) -> PathBuf {
        let path = node.local_path();
        let folder = self.stored(&node.at(path.parent().unwrap()));
        folder.local_path().join(path.file_name().unwrap())
    }

    /// Whether the name is found: listed in exactly this spelling, or on a
    /// server a folder, which it is asked to go into.
    fn is_listed(&self, node: &LocalNode) -> bool {
        let place = self.place(node);
        if self.kind != Kind::Phone && self.stored(node).local_path().is_dir() {
            return true;
        }
        node.at(&place).local_exists() || self.ghosts.lock().unwrap().contains(&place)
    }

    /// Refuses `target` when its name is listed. What the storage has under
    /// it otherwise is another item: a file is removed, to be written over,
    /// and a phone goes on listing both.
    fn write_over(&self, target: &LocalNode) -> Result<LocalNode, TransferError> {
        if self.is_listed(target) {
            return Err(TransferError::Exists("Target file already exists".into()));
        }
        let stored = self.stored(target);
        if stored.local_exists() {
            if stored.local_info(None)?.kind == NodeKind::Directory {
                return Err(TransferError::failed("General error"));
            }
            stored.local_delete()?;
            self.add_ghost(target);
        }
        Ok(stored)
    }

    fn add_ghost(&self, node: &LocalNode) {
        if self.kind == Kind::Phone {
            self.ghosts.lock().unwrap().insert(self.place(node));
        }
    }
}

impl Provider for Overwriting {
    fn path(&self, node: &LocalNode) -> Option<PathBuf> {
        (!self.is_inside(node.local_path())).then(|| node.local_path().to_path_buf())
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let kind = match self.kind {
            _ if !self.is_inside(node.local_path()) => "ext4",
            Kind::Phone => "mtpfs",
            _ => "ftp",
        };
        Some(FilesystemInfo {
            kind: Some(kind.into()),
            free: Some(self.free.load(Ordering::SeqCst)),
            id: Some(kind.into()),
        })
    }

    fn has_sibling_staging(&self) -> bool {
        self.kind == Kind::Phone
    }

    fn native_copy_keeps_name(&self, node: &LocalNode, target_folder: &dyn Node) -> bool {
        let target = local::local_path_of(target_folder);
        self.kind == Kind::Phone && self.is_inside(node.local_path()) && self.is_inside(&target)
    }

    fn name_lookup(&self, node: &LocalNode) -> NameLookup {
        match self.kind {
            _ if !self.is_inside(node.local_path()) => NameLookup::AsStored,
            Kind::Phone => NameLookup::BySpellingOnDevice,
            _ => NameLookup::BySpelling,
        }
    }

    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        if self.is_inside(node.local_path()) {
            self.ask("exists", node).is_ok() && self.is_listed(node)
        } else {
            node.local_exists()
        }
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        self.ask("info", node)?;
        if !self.is_inside(node.local_path()) {
            return node.local_info(cancel);
        }
        if !self.is_listed(node) {
            return Err(TransferError::NotFound("File not found".into()));
        }
        Ok(NodeInfo {
            identity: None,
            mode: None,
            ..self.stored(node).local_info(cancel)?
        })
    }

    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        self.ask("children", node)?;
        let folder = self.stored(node);
        let mut names: BTreeSet<OsString> = folder
            .local_children(cancel)?
            .iter()
            .map(|child| child.name())
            .collect();
        for ghost in self.ghosts() {
            if ghost.parent() == Some(folder.local_path()) {
                names.extend(ghost.file_name().map(OsString::from));
            }
        }
        let mut children: Vec<Box<dyn Node>> = Vec::new();
        for name in names {
            children.push(Box::new(node.at(node.local_path().join(name))));
        }
        if self.lower_first {
            children.reverse();
        }
        Ok(children)
    }

    /// Making a folder never replaces anything. A phone lists the refused
    /// one all the same.
    fn create_directory(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<(), TransferError> {
        self.ask("create_directory", node)?;
        if self.kind == Kind::AgreeingServer && self.stored(node).local_exists() {
            return Ok(());
        }
        if self.is_listed(node) {
            return Err(TransferError::Exists("Target file already exists".into()));
        }
        let stored = self.stored(node);
        if stored.local_exists() {
            self.add_ghost(node);
            return Err(TransferError::failed("General error"));
        }
        stored.local_create_directory(cancel)
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        let target = node.at(local::local_path_of(target));
        self.ask("copy_file", &target)?;
        node.local_copy_file(&self.write_over(&target)?, cancel, progress)
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        let target = node.at(local::local_path_of(target));
        if self.is_inside(node.local_path()) != self.is_inside(target.local_path()) {
            return Err(TransferError::NotSupported("Operation not supported".into()));
        }
        self.ask("move_native", &target)?;
        let folder = |node: &LocalNode| self.stored(node).local_path().parent().map(Path::to_path_buf);
        if self.kind == Kind::Phone && folder(node) != folder(&target) && node.name() != target.name() {
            return Err(TransferError::failed(
                "This device cannot rename an item it moves",
            ));
        }
        let source = self.stored(node);
        let stored = self.write_over(&target)?;
        source.local_move_native(&stored, cancel)?;
        let mut ghosts = self.ghosts.lock().unwrap();
        *ghosts = std::mem::take(&mut *ghosts)
            .into_iter()
            .map(|ghost| match ghost.strip_prefix(source.local_path()) {
                Ok(below) if below != Path::new("") => stored.local_path().join(below),
                _ => ghost,
            })
            .collect();
        Ok(())
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        let target = node.at(local::local_path_of(target));
        self.ask("replace_native", &target)?;
        if self.kind == Kind::Phone {
            return Err(TransferError::ReplaceUnsupported(
                "Operation not supported".into(),
            ));
        }
        self.stored(node)
            .local_replace_native(&self.stored(&target), cancel)
    }

    /// Deleting one of two names a phone lists for one item deletes that
    /// item, and the other name can then no longer be deleted.
    fn delete(&self, node: &LocalNode) -> Result<(), TransferError> {
        self.ask("delete", node)?;
        if !self.is_inside(node.local_path()) {
            return node.local_delete();
        }
        let (place, stored) = (self.place(node), self.stored(node));
        if stored.local_info(None)?.kind == NodeKind::Directory && !self.children(node, None)?.is_empty() {
            return Err(TransferError::failed("Directory not empty"));
        }
        stored.local_delete()?;
        let was_ghost = self.ghosts.lock().unwrap().remove(&place);
        if was_ghost {
            self.add_ghost(&stored);
        }
        Ok(())
    }

    fn flush(&self, _node: &LocalNode, _published: &[ItemIdentity]) -> Result<(), TransferError> {
        Ok(())
    }
}
