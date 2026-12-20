// SPDX-License-Identifier: AGPL-3.0-only
//! The C library's locale, set from the environment one category at a
//! time where the whole cannot be set.
//!
//! GTK sets the process locale in `gtk_init` with `setlocale(LC_ALL, "")`.
//! The C library refuses that call as a whole when any category names a
//! locale the system has not generated, and the process then stays in the
//! C locale: a desktop whose `LANG` is `en_GB.UTF-8`, not generated, and
//! whose regional format (KDE's Formats, GNOME's Region) sets `LC_TIME`
//! and `LC_NUMERIC` to `de_CH.UTF-8`, which is, gets US dates instead of
//! `26.11.2026`. So before GTK starts, the app tries the whole locale, and
//! where that fails sets each category that can be set on its own, as a
//! shell's `locale` reports them; the character set falls back to
//! `C.UTF-8` so file names keep being read as UTF-8. GTK is then told not
//! to set the locale again.
//!
//! No `GLib` or GTK binding sets the C library's locale, so this is the
//! one place the app calls `setlocale` itself ([`set_locale`]).

use std::ffi::{CStr, CString};

use gtk::glib;

/// A locale category and its name, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Category {
    /// The C library's number for it.
    id: libc::c_int,
    /// Its name, such as `LC_TIME`.
    name: &'static str,
}

/// Every category the environment can set on its own, `LC_CTYPE` first.
const CATEGORIES: &[Category] = &[
    Category {
        id: libc::LC_CTYPE,
        name: "LC_CTYPE",
    },
    Category {
        id: libc::LC_NUMERIC,
        name: "LC_NUMERIC",
    },
    Category {
        id: libc::LC_TIME,
        name: "LC_TIME",
    },
    Category {
        id: libc::LC_COLLATE,
        name: "LC_COLLATE",
    },
    Category {
        id: libc::LC_MONETARY,
        name: "LC_MONETARY",
    },
    Category {
        id: libc::LC_MESSAGES,
        name: "LC_MESSAGES",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_PAPER,
        name: "LC_PAPER",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_NAME,
        name: "LC_NAME",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_ADDRESS,
        name: "LC_ADDRESS",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_TELEPHONE,
        name: "LC_TELEPHONE",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_MEASUREMENT,
        name: "LC_MEASUREMENT",
    },
    #[cfg(target_env = "gnu")]
    Category {
        id: libc::LC_IDENTIFICATION,
        name: "LC_IDENTIFICATION",
    },
];

/// The whole locale.
const ALL: Category = Category {
    id: libc::LC_ALL,
    name: "LC_ALL",
};

/// The character set a process keeps when the environment's is missing:
/// the C locale with UTF-8, which every glibc since 2.35 has built in.
const UTF8_FALLBACK: &str = "C.UTF-8";

/// What setting the locale came to: each category and the locale it was
/// set to, or `None` where it stayed in the C locale.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    /// Whether the whole locale was set at once.
    whole: bool,
    /// Each category tried on its own, and what it was set to.
    categories: Vec<(&'static str, Option<String>)>,
}

/// Sets the locale from the environment with `set`, which takes a category
/// and a locale name (`""` for the environment's) and returns the name it
/// set, or `None` when the C library refused: the whole locale if it can,
/// else each category on its own, the character set falling back to
/// [`UTF8_FALLBACK`].
fn apply_with(mut set: impl FnMut(Category, &str) -> Option<String>) -> Outcome {
    if set(ALL, "").is_some() {
        return Outcome {
            whole: true,
            categories: Vec::new(),
        };
    }
    let categories = CATEGORIES
        .iter()
        .map(|category| {
            let applied = set(*category, "").or_else(|| {
                (category.id == libc::LC_CTYPE)
                    .then(|| set(*category, UTF8_FALLBACK))
                    .flatten()
            });
            (category.name, applied)
        })
        .collect();
    Outcome {
        whole: false,
        categories,
    }
}

/// Sets the process locale from the environment as GTK would, category by
/// category where a category's locale is missing, and keeps GTK from
/// setting it again. Call it on the main thread before any other thread
/// starts and before GTK initializes, as `application::run` does.
pub(super) fn apply_from_environment() {
    let outcome = apply_with(set_locale);
    if !outcome.whole {
        let applied: Vec<String> = outcome
            .categories
            .iter()
            .map(|(name, locale)| format!("{name}={}", locale.as_deref().unwrap_or("C")))
            .collect();
        glib::g_debug!(
            ox_core::LOG_DOMAIN,
            "The environment's locale is not available as a whole; set by category: {}",
            applied.join(", ")
        );
    }
    gtk::disable_setlocale();
}

/// `setlocale(category, locale)`: the locale's name as the C library set
/// it, or `None` when it refused (the locale is missing).
#[expect(
    unsafe_code,
    reason = "no GLib or GTK binding sets the C library's locale; the one call is isolated here"
)]
fn set_locale(category: Category, locale: &str) -> Option<String> {
    let locale = CString::new(locale).ok()?;
    // SAFETY: `setlocale` is not thread-safe, so it is called only from
    // `apply_from_environment`, on the main thread, before the app starts
    // any other thread and before GTK initializes. `locale` is a valid
    // NUL-terminated string that lives through the call, and `category`
    // is one of libc's own constants. The returned pointer, when not null,
    // points to a NUL-terminated string the C library owns, which is
    // copied at once, before any other `setlocale` call could change it.
    let set = unsafe { libc::setlocale(category.id, locale.as_ptr()) };
    if set.is_null() {
        return None;
    }
    // SAFETY: as above: not null, NUL-terminated and still valid here.
    let name = unsafe { CStr::from_ptr(set) };
    Some(name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A C library that has `de_CH.UTF-8` and `C.UTF-8` but not
    /// `en_GB.UTF-8`, in an environment with `LANG=en_GB.UTF-8` and
    /// `LC_TIME` and `LC_NUMERIC` in `de_CH.UTF-8`, as KDE's Formats set
    /// them: the whole locale fails, the region's categories apply, the
    /// character set falls back to UTF-8, and the rest stays C.
    #[test]
    fn a_missing_locale_leaves_the_other_categories_set() {
        let environment = |category: Category| match category.name {
            "LC_TIME" | "LC_NUMERIC" => "de_CH.UTF-8",
            _ => "en_GB.UTF-8",
        };
        let available = ["de_CH.UTF-8", "C.UTF-8"];
        let mut calls = Vec::new();
        let outcome = apply_with(|category, locale| {
            calls.push((category.name, locale.to_owned()));
            if category.id == libc::LC_ALL {
                return None;
            }
            let wanted = if locale.is_empty() {
                environment(category)
            } else {
                locale
            };
            available.contains(&wanted).then(|| wanted.to_owned())
        });
        assert!(!outcome.whole);
        let set = |name: &str| {
            outcome
                .categories
                .iter()
                .find(|(category, _)| *category == name)
                .and_then(|(_, locale)| locale.clone())
        };
        assert_eq!(set("LC_TIME").as_deref(), Some("de_CH.UTF-8"));
        assert_eq!(set("LC_NUMERIC").as_deref(), Some("de_CH.UTF-8"));
        assert_eq!(set("LC_CTYPE").as_deref(), Some("C.UTF-8"), "UTF-8 file names");
        assert_eq!(set("LC_MESSAGES"), None, "stays C");
        assert_eq!(set("LC_COLLATE"), None);
        assert_eq!(calls[0], ("LC_ALL", String::new()), "the whole locale first");
        assert_eq!(calls[1], ("LC_CTYPE", String::new()));
        assert_eq!(calls[2], ("LC_CTYPE", UTF8_FALLBACK.to_owned()));
        assert_eq!(
            calls.iter().filter(|(_, locale)| locale == UTF8_FALLBACK).count(),
            1,
            "only the character set falls back"
        );
    }

    /// A locale the C library has as a whole is set at once, as GTK sets
    /// it, and nothing is tried category by category.
    #[test]
    fn an_available_locale_is_set_whole() {
        let mut calls = 0;
        let outcome = apply_with(|_, _| {
            calls += 1;
            Some("de_CH.UTF-8".to_owned())
        });
        assert!(outcome.whole);
        assert_eq!(outcome.categories, []);
        assert_eq!(calls, 1);
    }

    /// Every category is tried, and `LC_ALL` is not among them.
    #[test]
    fn every_category_is_tried_once() {
        let names: Vec<&str> = CATEGORIES.iter().map(|category| category.name).collect();
        assert_eq!(names[0], "LC_CTYPE", "the character set first");
        assert!(names.contains(&"LC_TIME") && names.contains(&"LC_NUMERIC"));
        assert!(!names.contains(&"LC_ALL"));
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
    }
}
