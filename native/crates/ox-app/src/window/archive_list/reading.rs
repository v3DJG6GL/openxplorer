// SPDX-License-Identifier: AGPL-3.0-only
//! Reading an archive for its list ([`super::ArchiveList`]), or why there
//! is none. While it is read, and in the list's place, the loading view
//! shows ([`crate::window::preview_loading::LoadingView`]).
//!
//! An archive is read because it was selected, not because the user opened
//! it. So a file kept online only is never read (DEV-016), nor one on a
//! network file system with network previews off (VIEW-058); no password is
//! asked, nothing is unpacked to disk, and the reading ends at
//! [`ContentsLimits::PREVIEW`] or as another file is selected.

use gtk::gio;
use gtk::prelude::*;
use ox_core::archive::{ArchiveContents, ArchiveError, ContentsLimits};
use ox_core::transfer::Cancellation;

use crate::window::quick_preview::{readable_path, Unread};

/// Why an archive has no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) enum Unlisted {
    /// It is kept online only.
    OnlineOnly,
    /// It may not be read, or cannot be, with the reason to show, if any.
    Failed(Option<String>),
}

/// Reads what the archive at `uri` holds; with `local_only` (network
/// previews off) only one on no network file system. `cancellable` ends it.
pub(in crate::window) async fn read_archive(
    uri: String,
    local_only: bool,
    cancellable: &gio::Cancellable,
) -> Result<ArchiveContents, Unlisted> {
    match readable_path(uri.clone(), local_only).await {
        Ok(_) => {}
        // One with no path of its own is read by GIO where network previews
        // are on.
        Err(Unread::Refused) if !local_only => {}
        Err(Unread::Refused) => return Err(Unlisted::Failed(None)),
        Err(Unread::OnlineOnly) => return Err(Unlisted::OnlineOnly),
    }
    let cancellation = Cancellation::new();
    let stop = cancellation.clone();
    let handler = cancellable.connect_cancelled(move |_| stop.cancel());
    let read = crate::archive_view::archive_browser()
        .contents_in_background(uri, ContentsLimits::PREVIEW, cancellation)
        .await;
    if let Some(handler) = handler {
        cancellable.disconnect_cancelled(handler);
    }
    read.map_err(|error| {
        // Without a sandbox "No preview available." says it all.
        let reason = (error != ArchiveError::NoSandbox).then(|| error.to_string());
        Unlisted::Failed(reason)
    })
}
