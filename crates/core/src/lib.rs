//! Qelvo core: manifests, downloads, verification, Java, accounts, instances,
//! content management, modpacks, launch plans, crash analysis and updates.
//!
//! This crate has no UI dependency and can be tested on its own.

rust_i18n::i18n!("../../locales", fallback = "en");

/// Translate a catalog key into the active interface language (shared with the
/// application through `rust-i18n`'s process-wide locale).
#[macro_export]
macro_rules! t {
    ($($arg:tt)*) => {
        ::std::borrow::Cow::into_owned(rust_i18n::t!($($arg)*))
    };
}

pub mod accounts;
pub mod config;
pub mod content;
pub mod crash;
pub mod curseforge;
pub mod domains;
pub mod download;
pub mod hash;
pub mod instances;
pub mod java;
pub mod key_store;
pub mod launch;
pub mod loaders;
pub mod logs;
pub mod manifest;
pub mod modpack;
pub mod modrinth;
pub mod nbt;
pub mod paths;
pub mod rules;
pub mod settings;
pub mod theme_pack;
pub mod update;
