// SPDX-License-Identifier: AGPL-3.0-only
//! PDFs' thumbnails drawn by the app itself (VIEW-057), for a desktop
//! without a PDF thumbnailer the app can ask: KDE Plasma's is a plugin
//! only Dolphin loads, and it installs no thumbnailer service. After the
//! service and the desktop's thumbnailers, a PDF's first page is drawn by
//! poppler's `pdftoppm` in the thumbnailers' sandbox, as the Preview pane
//! draws its pages, framed as a document's thumbnail is, and written into
//! the shared cache ([`documents::write_pdf_thumbnail`]). Without
//! bubblewrap or `pdftoppm` the PDF keeps its icon, as one that cannot be
//! drawn does.
//!
//! Unlike an office document's, which costs a run of `LibreOffice`, a
//! PDF's thumbnail is made at every size, a row of Details included, as
//! a desktop thumbnailer makes it on GNOME: the Details pane shows the
//! thumbnail the cache holds, so a PDF selected in Details shows its page
//! there, once it is made ([`super::written`]).

use std::path::Path;

use ox_core::entry::ThumbnailFlavor;

use super::{documents, making, thumbnailers, Made, Missing, PreviewRequest};

/// Whether `request` is for a PDF ([`documents::is_pdf`]).
pub(super) fn is_pdf(request: &PreviewRequest) -> bool {
    let name = request.uri.rsplit('/').next().unwrap_or_default();
    // A name that is not UTF-8 keeps U+FFFD for its bytes; only the
    // extension matters here.
    let name = ox_core::location::unquote_lossy(name);
    documents::is_pdf(&request.content_type, &name)
}

/// The thumbnail of the PDF `request` asks for, once no thumbnailer of the
/// desktop's drew it (`missing`, which stands when the app cannot draw it
/// either), made on the thumbnailers' slots ([`making`]); a request
/// dropped first is asked again the next time the item is shown.
pub(super) async fn after_thumbnailers(
    request: &PreviewRequest,
    cache_dir: &Path,
    modified: u64,
    flavor: ThumbnailFlavor,
    missing: Missing,
) -> Result<Made, Missing> {
    let job = thumbnailers::Job {
        cache_dir: cache_dir.to_path_buf(),
        uri: request.uri.clone(),
        content_type: request.content_type.clone(),
        modified,
        flavor,
        size: request.size,
        shown: request.pixels,
    };
    // A Recently used files row has no path of its own: its file is the
    // one drawn.
    let target = request.target_uri.clone();
    let made = making(request)
        .blocking_in_turn(&|| request.on_screen.get(), move |cancel| {
            documents::write_pdf_thumbnail(&job, target.as_deref(), cancel)
        })
        .await;
    match made {
        Some(Ok(made)) => Ok(made),
        // A PDF that ran out of time once is tried again when it is shown
        // again, as a busy computer may have slowed it.
        None | Some(Err(documents::Failure::Cancelled | documents::Failure::TimedOut)) => Err(Missing::Later),
        Some(Err(
            documents::Failure::Unavailable | documents::Failure::Refused | documents::Failure::Failed,
        )) => Err(missing),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gtk::prelude::*;
    use gtk::{gio, glib};
    use ox_core::entry::{thumbnail_file, ThumbnailFlavor};

    use super::super::{make_thumbnail_with, Catalogue, OnScreen};
    use super::*;
    use crate::test_support::desktop_setting::DesktopSetting;
    use crate::test_support::pdfs;

    /// The request for the PDF at `path` at the normal size.
    fn request_of(path: &Path) -> PreviewRequest {
        PreviewRequest {
            uri: gio::File::for_path(path).uri().to_string(),
            content_type: "application/pdf".to_owned(),
            modified: Some(1_700_000_000),
            size: None,
            pixels: 128,
            local_only: false,
            target_uri: None,
            on_network: false,
            on_screen: OnScreen::default(),
        }
    }

    /// With no thumbnailer of the desktop's for PDFs, the app draws the
    /// PDF's first page itself, and writes it into the cache.
    ///
    /// parity: VIEW-057
    #[gtk::test]
    fn after_the_desktops_thumbnailers_the_app_draws_a_pdf() {
        let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
            return;
        };
        let folder = tempfile::tempdir().expect("a temporary folder");
        let cache = folder.path().join("cache");
        let item = folder.path().join("Floor plan.pdf");
        pdfs::write(&item, &[(0x33, 0x66, 0xcc)]);
        let request = request_of(&item);

        let made = glib::MainContext::default()
            .block_on(make_thumbnail_with(
                &request,
                &cache,
                Some(Arc::new(Catalogue::for_test(Vec::new()))),
                ThumbnailFlavor::Normal,
                1_700_000_000,
            ))
            .expect("a thumbnail");

        assert!(documents::drew_pdf(&request.uri));
        assert_eq!(
            made.path,
            thumbnail_file(&cache, &request.uri, ThumbnailFlavor::Normal)
        );
    }

    /// With the desktop's thumbnailers turned off
    /// (`org.gnome.desktop.thumbnailers disable-all`), no PDF is drawn
    /// either: the user's choice covers the app's own thumbnailer.
    ///
    /// parity: VIEW-057
    #[gtk::test]
    fn thumbnailers_turned_off_draw_no_pdf() {
        const SCHEMA: &str = "org.gnome.desktop.thumbnailers";
        let has_schema = gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(SCHEMA, true))
            .is_some();
        let setting = has_schema
            .then(|| DesktopSetting::in_memory(gio::Settings::new(SCHEMA), "disable-all"))
            .flatten();
        let Some(setting) = setting else {
            eprintln!("skipped: the thumbnailers' settings are not kept in memory here");
            return;
        };
        let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
            return;
        };
        setting.set_boolean(true);
        let folder = tempfile::tempdir().expect("a temporary folder");
        let cache = folder.path().join("cache");
        let item = folder.path().join("Turned off.pdf");
        pdfs::write(&item, &[(0x33, 0x66, 0xcc)]);
        let request = request_of(&item);

        let made = glib::MainContext::default().block_on(make_thumbnail_with(
            &request,
            &cache,
            None,
            ThumbnailFlavor::Normal,
            1_700_000_000,
        ));

        assert_eq!(made.map(|made| made.path), Err(Missing::TurnedOff));
        assert!(!documents::drew_pdf(&request.uri), "pdftoppm never started");
        assert!(!thumbnail_file(&cache, &request.uri, ThumbnailFlavor::Normal).exists());
    }
}
