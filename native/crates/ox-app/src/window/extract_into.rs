// SPDX-License-Identifier: AGPL-3.0-only
//! Extract all… into the folder the dialog names (ARC-009, ARC-011), as
//! Windows Explorer extracts:
//!
//! - A folder that does not exist yet is created, with any missing
//!   parents, and receives the archive's contents. An archive holding one
//!   top-level folder of the same name gives that folder, not
//!   `tidewater/tidewater`.
//! - An existing folder (`Downloads`) receives the contents directly. The
//!   archive is unpacked into a private hidden folder inside it first,
//!   with every safety check of the extractor; then its items are moved
//!   in through the usual name-conflict question (Replace, Skip, Keep
//!   both), so nothing is replaced without asking. The private folder is
//!   removed afterwards, with whatever the user chose to skip.
//!
//! The extraction starts at once, as in Explorer. Checking the archive is
//! its first step, which goes on from the dialog's check, finished or not
//! ([`ArchiveCheck`]). A refusal or Cancel leaves nothing, not even the
//! parents that were created.
//!
//! Either way Undo takes the extracted items away again, as Undo Copy
//! (OPS-029). Links that cannot be extracted safely and special files
//! are left out, and items whose names the folder cannot store get new
//! ones; a message names them afterwards (ARC-014, ARC-016). Into an
//! existing folder every link is left out. The extraction shows in the transfer panel, and the result
//! is shown in the tab it started from if that is still in front, else
//! in a new tab, or its folder is listed again. Cancel just stops, with
//! no message, as in Windows Explorer.

use std::cell::Cell;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use ox_core::archive::{
    lift_same_named_folder, private_extraction_name, ArchiveCheck, ArchiveError, ExtractedFolder,
    ExtractionRequest, ZipExtractor,
};
use ox_core::gio_node::GioNode;
use ox_core::location::{parent_location, validate_name};
use ox_core::ops::UndoRecord;
use ox_core::transfer::{Cancellation, Node, TransferMode, TransferResult};

use crate::archive_view::{
    extraction_changes, extraction_failure_text, settle_arrivals, ArchiveTarget, ExtractionChoice,
    EXTRACTION_STOPPED,
};

use super::archive_actions::OPERATION_RUNNING;
use super::file_ops::IncomingItems;
use super::session::TabId;
use super::transfer_panel::TransferKind;
use super::BrowserWindow;

/// Shown in the transfer panel while the archive is checked.
const PREPARING: &str = crate::i18n::message_id("Preparing extraction…");

/// The folder field names a file.
const NOT_A_FOLDER: &str =
    crate::i18n::message_id("A file with that name is already there. Choose a folder to extract to.");

/// What the dialog's folder is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Nothing has the name yet: it is created.
    Missing,
    /// An existing folder: the contents go into it.
    Folder,
    /// A file or something else: refused.
    Other,
}

/// Looks `uri` up, following a symlinked folder as a folder.
async fn target_of(uri: &str) -> Result<Target, String> {
    let queried = gio::File::for_uri(uri)
        .query_info_future(
            gio::FILE_ATTRIBUTE_STANDARD_TYPE,
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await;
    match queried {
        Ok(info) if info.file_type() == gio::FileType::Directory => Ok(Target::Folder),
        Ok(_) => Ok(Target::Other),
        Err(error) if error.matches(gio::IOErrorEnum::NotFound) => Ok(Target::Missing),
        Err(error) => Err(ox_core::system_error::message_of(&error)),
    }
}

/// The URIs of the items directly inside `folder`. Blocking.
fn children_of(folder: &str) -> Result<Vec<String>, glib::Error> {
    let folder = gio::File::for_uri(folder);
    let children = folder.enumerate_children(
        gio::FILE_ATTRIBUTE_STANDARD_NAME,
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        gio::Cancellable::NONE,
    )?;
    let mut uris = Vec::new();
    while let Some(info) = children.next_file(gio::Cancellable::NONE)? {
        uris.push(folder.child(info.name()).uri().to_string());
    }
    Ok(uris)
}

/// The folder to show after an extraction, and the title and text of the
/// message about items renamed or left out, if any.
type ShownFolder = (String, Option<(&'static str, String)>);

/// Creates `folder` and its missing parents, and returns those it created,
/// each after its parent; an existing one is fine. Blocking.
fn make_folder(folder: &str) -> Result<Vec<gio::File>, glib::Error> {
    let mut missing = Vec::new();
    let mut next = Some(gio::File::for_uri(folder));
    while let Some(folder) = next.filter(|folder| !folder.query_exists(gio::Cancellable::NONE)) {
        next = folder.parent();
        missing.push(folder);
    }
    let mut made = Vec::new();
    while let Some(folder) = missing.pop() {
        match folder.make_directory(gio::Cancellable::NONE) {
            Ok(()) => made.push(folder),
            Err(error) if error.matches(gio::IOErrorEnum::Exists) => {}
            Err(error) => {
                remove_made_folders(made);
                return Err(error);
            }
        }
    }
    Ok(made)
}

/// Takes away the folders [`make_folder`] made, when nothing was extracted
/// into them; one that holds anything stays, with its parents. Blocking.
fn remove_made_folders(made: Vec<gio::File>) {
    for folder in made.into_iter().rev() {
        let is_empty = children_of(&folder.uri()).is_ok_and(|children| children.is_empty());
        if !is_empty || folder.delete(gio::Cancellable::NONE).is_err() {
            return;
        }
    }
}

/// Lets the first extractor go on from `check`, the dialog's.
fn going_on_from(check: Option<ArchiveCheck>) -> impl Fn(ZipExtractor) -> ZipExtractor {
    let check = Cell::new(check);
    move |extractor| match check.take() {
        Some(check) => extractor.with_check(check),
        None => extractor,
    }
}

/// The last part of `uri`, decoded, as a name.
fn last_name(uri: &str) -> Option<String> {
    gio::File::for_uri(uri)
        .basename()
        .and_then(|name| name.to_str().map(str::to_owned))
}

impl BrowserWindow {
    /// Extracts `archive` where the user chose (see the module), going on
    /// from `check`.
    pub(super) fn extract_archive(
        &self,
        archive: &ArchiveTarget,
        choice: ExtractionChoice,
        check: Option<ArchiveCheck>,
        origin: Option<TabId>,
    ) {
        // The dialog may have stayed open while another write or an
        // update began.
        if !self.may_start_archive_operation() {
            return;
        }
        // Folders are made before the panel shows and items moved in and
        // the private folder removed after: no drive is formatted until
        // all of it is done (DEV-012).
        let writing = self.context().hold_write();
        let archive = archive.clone();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                let _writing = writing;
                let result = match target_of(&choice.target_uri).await {
                    Ok(Target::Missing) => window.extract_into_new_folder(&archive, &choice, check).await,
                    Ok(Target::Folder) => {
                        window
                            .extract_into_existing_folder(&archive, &choice, check)
                            .await
                    }
                    Ok(Target::Other) => Err(ox_core::i18n::gettext_static(NOT_A_FOLDER).to_owned()),
                    Err(message) => Err(message),
                };
                match result {
                    Ok(Some((shown, changes))) => {
                        window.conclude_extraction(&shown, &choice, origin);
                        // ARC-014, ARC-016: renamed items and those left
                        // out are named.
                        if let Some((title, text)) = changes {
                            window.show_result_dialog(title, &text);
                        }
                    }
                    // Windows Explorer says nothing after Cancel.
                    Ok(None) => {}
                    Err(text) => {
                        window.show_result_dialog(ox_core::i18n::gettext_static(EXTRACTION_STOPPED), &text);
                    }
                }
            }
        ));
    }

    /// Creates the chosen folder and extracts into it. Returns the folder
    /// to show and the message about items renamed or left out, or `None` when
    /// the user cancelled.
    async fn extract_into_new_folder(
        &self,
        archive: &ArchiveTarget,
        choice: &ExtractionChoice,
        check: Option<ArchiveCheck>,
    ) -> Result<Option<ShownFolder>, String> {
        let target = &choice.target_uri;
        let parent =
            parent_location(target).ok_or_else(|| ox_core::i18n::gettext_static(NOT_A_FOLDER).to_owned())?;
        let name = last_name(target).unwrap_or_default();
        let name = validate_name(&name)
            .map_err(|error| error.to_string())?
            .to_owned();
        let missing_parent = parent.clone();
        let made = gio::spawn_blocking(move || make_folder(&missing_parent))
            .await
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            .map_err(|error| ox_core::system_error::message_of(&error))?;
        let request = ExtractionRequest {
            archive_uri: archive.uri.clone(),
            destination_uri: parent,
            folder_name: name,
        };
        let extracted = self.run_extraction(request, going_on_from(check)).await;
        if !matches!(extracted, Ok(Ok(_))) {
            gio::spawn_blocking(move || remove_made_folders(made))
                .await
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
        let extracted = match extracted? {
            Err(error) if error.is_cancelled() => return Ok(None),
            extracted => extracted.map_err(|error| extraction_failure_text(&error))?,
        };
        let lifted = gio::spawn_blocking(move || lift_same_named_folder(extracted))
            .await
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        self.remember_extraction(&lifted.uri);
        let changes = extraction_changes(&lifted, &[], true);
        Ok(Some((lifted.uri, changes)))
    }

    /// Extracts into a private folder inside the chosen one, then moves
    /// the items in with the name-conflict question. Returns the folder
    /// to show and the message about items renamed or left out, or `None` when
    /// the user cancelled.
    async fn extract_into_existing_folder(
        &self,
        archive: &ArchiveTarget,
        choice: &ExtractionChoice,
        check: Option<ArchiveCheck>,
    ) -> Result<Option<ShownFolder>, String> {
        let target = choice.target_uri.clone();
        let private = private_extraction_name().map_err(|error| error.to_string())?;
        let request = ExtractionRequest {
            archive_uri: archive.uri.clone(),
            destination_uri: target.clone(),
            folder_name: private,
        };
        let going_on = going_on_from(check);
        // Errors name the chosen folder, not the private one.
        let mut extracted = match self
            .run_extraction(request, |extractor| going_on(extractor).into_existing_folder())
            .await?
        {
            Err(error) if error.is_cancelled() => return Ok(None),
            extracted => extracted.map_err(|error| extraction_failure_text(&error))?,
        };
        let staging = extracted.uri.clone();
        let listed = staging.clone();
        let items = gio::spawn_blocking(move || children_of(&listed))
            .await
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let uris = match items {
            Ok(uris) => uris,
            Err(error) => {
                self.discard_private_folder(staging).await;
                return Err(ox_core::system_error::message_of(&error));
            }
        };
        let moved = if uris.is_empty() {
            Some(TransferResult::default())
        } else {
            let incoming = IncomingItems {
                mode: TransferMode::Move,
                uris,
                destination_folder: target.clone(),
            };
            self.move_extracted_items(incoming, &archive.uri)
                .await
                .map(|outcome| outcome.result)
        };
        self.discard_private_folder(staging).await;
        let Some(result) = moved else {
            return Ok(None);
        };
        let not_arrived = settle_arrivals(&mut extracted, &result);
        // The private folder's name means nothing to the user: the message
        // names the chosen folder.
        extracted.name = last_name(&target).unwrap_or_default();
        let changes = extraction_changes(&extracted, &not_arrived, !result.cancelled);
        if !result.cancelled {
            return Ok(Some((target, changes)));
        }
        // Cancel keeps what is there already. Only what the user could not
        // know is said about it: new names, and what was left out.
        if let Some((title, text)) = changes.filter(|_| !result.landed.is_empty()) {
            self.show_result_dialog(title, &text);
        }
        Ok(None)
    }

    /// Remembers the extraction that made the folder at `uri` for Undo, as
    /// Windows' Undo of Extract All is an Undo Copy: it takes the folder
    /// away to the Recycle Bin, asking first when something in it changed
    /// since (OPS-030), and Redo brings it back. A folder the dialog's
    /// path needed above it stays.
    pub(super) fn remember_extraction(&self, uri: &str) {
        self.context().record_operation(UndoRecord::Copy {
            copies: vec![uri.to_owned()],
        });
    }

    /// Removes the private folder of an extraction into an existing
    /// folder, with anything the user chose to skip. Never follows links.
    async fn discard_private_folder(&self, uri: String) {
        let removed = gio::spawn_blocking(move || GioNode::new(&uri).delete_staging(None))
            .await
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        if let Err(error) = removed {
            self.show_message(&ox_core::i18n::format_message(
                "Could not remove the extraction's temporary folder: {error}",
                &[("error", &error.to_string())],
            ));
        }
    }

    /// Runs `request` with the transfer panel and the window's progress,
    /// with the extractor that `adjust` makes of the window's, for example
    /// one extracting only some members. A password-protected ZIP asks for
    /// its password and runs again (`archive_password`); Cancel there is
    /// [`ArchiveError::Cancelled`].
    ///
    /// # Errors
    ///
    /// Why it did not start: an operation that began after the caller's
    /// check holds the panel.
    pub(super) async fn run_extraction(
        &self,
        request: ExtractionRequest,
        adjust: impl Fn(ZipExtractor) -> ZipExtractor,
    ) -> Result<Result<ExtractedFolder, ArchiveError>, String> {
        let refusal = std::cell::RefCell::new(None);
        let archive_uri = request.archive_uri.clone();
        let extracted = self
            .with_archive_password(&archive_uri, |password| {
                let request = request.clone();
                let adjust = &adjust;
                let refusal = &refusal;
                async move {
                    let cancel = Cancellation::new();
                    let label = ox_core::i18n::gettext_static(PREPARING);
                    if !self.claim_transfer_panel(TransferKind::Archive, label, &cancel) {
                        refusal.replace(Some(ox_core::i18n::gettext_static(OPERATION_RUNNING).to_owned()));
                        return Err(ArchiveError::Cancelled);
                    }
                    self.update_archive_actions();
                    let mut extractor = adjust(
                        self.zip_extractor()
                            .with_progress(self.progress_reporter(&cancel)),
                    );
                    if let Some(password) = password {
                        extractor = extractor.with_password(password);
                    }
                    self.describe_extraction(&cancel, &request);
                    let extracted = extractor.extract_in_background(request, cancel).await;
                    self.finish_archive_operation();
                    extracted
                }
            })
            .await;
        match refusal.take() {
            Some(refusal) => Err(refusal),
            None => Ok(extracted),
        }
    }

    /// Shows `shown` (the extracted folder), or lists the chosen folder's
    /// parent again (ARC-011). Success is not mentioned, as in Windows
    /// Explorer.
    fn conclude_extraction(&self, shown: &str, choice: &ExtractionChoice, origin: Option<TabId>) {
        if choice.show_result && self.current_uri().as_deref() == Some(shown) {
            // Already in front: listing it again shows the new items.
            self.reload_tabs_showing(shown);
        } else if choice.show_result {
            let active = self.imp().session.borrow().active_id();
            let opened = if origin.is_some() && origin == active {
                self.navigate(shown)
            } else {
                self.add_tab(shown)
            };
            if let Err(error) = opened {
                self.show_message(&error.to_string());
            }
        } else {
            let listed = parent_location(shown).unwrap_or_else(|| shown.to_owned());
            self.reload_tabs_showing(&listed);
            self.reload_tabs_showing(shown);
        }
    }
}
