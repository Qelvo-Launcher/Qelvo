//! Qelvo core: manifests, downloads, verification, Java, accounts, instances,
//! content management, modpacks, launch plans, crash analysis and updates.
//!
//! This crate has no UI dependency and can be tested on its own.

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
