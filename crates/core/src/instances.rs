//! Game folders, instances, version isolation and instance management.

use crate::hash::atomic_write;
use crate::paths::{safe_join, safe_relative_path};
use crate::settings::GameSettingsPartial;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IsolationMode {
    /// All instances share the game folder root.
    None,
    /// Each instance gets `<root>/versions/<version_id>`.
    All,
    /// Only instances with mods/loaders get isolated directories.
    ModdedOnly,
}

impl IsolationMode {
    pub fn label(self) -> String {
        match self {
            Self::None => crate::t!("instances.isolation_none"),
            Self::All => crate::t!("instances.isolation_all"),
            Self::ModdedOnly => crate::t!("instances.isolation_modded_only"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameFolder {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub isolation: IsolationMode,
    pub icon: Option<PathBuf>,
}

impl GameFolder {
    pub fn new(name: &str, root: PathBuf) -> Self {
        let id = format!("folder-{}", now_millis());
        Self {
            id,
            name: name.to_string(),
            root,
            isolation: IsolationMode::None,
            icon: None,
        }
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoaderKind {
    Vanilla,
    Forge,
    NeoForge,
    Fabric,
    Quilt,
    OptiFine,
    LiteLoader,
    Cleanroom,
    LegacyFabric,
}

impl LoaderKind {
    pub fn label(self) -> String {
        match self {
            Self::Vanilla => crate::t!("core.vanilla"),
            Self::Forge => "Forge".into(),
            Self::NeoForge => "NeoForge".into(),
            Self::Fabric => "Fabric".into(),
            Self::Quilt => "Quilt".into(),
            Self::OptiFine => "OptiFine".into(),
            Self::LiteLoader => "LiteLoader".into(),
            Self::Cleanroom => "Cleanroom".into(),
            Self::LegacyFabric => "Legacy Fabric".into(),
        }
    }

    /// Stable machine identifier used for profile ids and file formats. Never
    /// localized; use [`Self::label`] for display.
    pub fn id(self) -> &'static str {
        match self {
            Self::Vanilla => "vanilla",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::OptiFine => "optifine",
            Self::LiteLoader => "liteloader",
            Self::Cleanroom => "cleanroom",
            Self::LegacyFabric => "legacyfabric",
        }
    }

    /// Whether the loader adds mods to the instance (used by ModdedOnly isolation).
    pub fn is_modded(self) -> bool {
        !matches!(self, Self::Vanilla)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoaderInfo {
    pub kind: LoaderKind,
    pub version: String,
    pub profile_version_id: String,
    pub parent_version: String,
    #[serde(default)]
    pub additional_components: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstanceKind {
    Vanilla,
    Modded,
    Modpack { format: PackFormat },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackFormat {
    CurseForge,
    Modrinth,
    Mcbbs,
    MultiMc,
    ServerAutoUpdate,
}

impl PackFormat {
    pub fn label(self) -> String {
        match self {
            Self::CurseForge => t!("core.instances.curseforge_modpack"),
            Self::Modrinth => t!("core.instances.modrinth_modpack"),
            Self::Mcbbs => t!("core.instances.mcbbs_modpack"),
            Self::MultiMc => t!("core.instances.multimc_instance"),
            Self::ServerAutoUpdate => t!("core.instances.server_auto_update"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    /// Version id used by the game and stored under `<root>/versions/<id>`.
    pub version_id: String,
    /// Base vanilla version (may differ from version_id when a loader profile is used).
    pub base_version: String,
    pub folder_id: String,
    #[serde(default)]
    pub loader: Option<LoaderInfo>,
    #[serde(default)]
    pub icon: Option<PathBuf>,
    #[serde(default)]
    pub kind: Option<InstanceKind>,
    #[serde(default)]
    pub overrides: GameSettingsPartial,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_played: Option<i64>,
}

impl Instance {
    pub fn new(name: &str, version_id: &str, folder_id: &str) -> Self {
        Self {
            id: format!("instance-{}", now_millis()),
            name: name.to_string(),
            version_id: version_id.to_string(),
            base_version: version_id.to_string(),
            folder_id: folder_id.to_string(),
            loader: None,
            icon: None,
            kind: Some(InstanceKind::Vanilla),
            overrides: GameSettingsPartial::default(),
            notes: String::new(),
            created_at: now_millis() as i64,
            last_played: None,
        }
    }

    pub fn is_modded(&self) -> bool {
        self.loader.as_ref().is_some_and(|l| l.kind.is_modded())
    }

    /// Working directory for this instance, honoring the folder isolation mode.
    pub fn game_dir(&self, folder: &GameFolder) -> PathBuf {
        let isolated = match folder.isolation {
            IsolationMode::None => false,
            IsolationMode::All => true,
            IsolationMode::ModdedOnly => self.is_modded(),
        };
        if isolated {
            folder.versions_dir().join(&self.version_id)
        } else {
            folder.root.clone()
        }
    }

    /// Version folder `<root>/versions/<version_id>` (never isolated from the
    /// game's version JSON and jar).
    pub fn version_dir(&self, folder: &GameFolder) -> PathBuf {
        folder.versions_dir().join(&self.version_id)
    }

    pub fn mods_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("mods")
    }
    pub fn resourcepacks_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("resourcepacks")
    }
    pub fn shaderpacks_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("shaderpacks")
    }
    pub fn saves_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("saves")
    }
    pub fn screenshots_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("screenshots")
    }
    pub fn schematics_dir(&self, folder: &GameFolder) -> PathBuf {
        self.game_dir(folder).join("schematics")
    }
}

pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InstanceStore {
    pub folders: Vec<GameFolder>,
    pub instances: Vec<Instance>,
}

impl InstanceStore {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn folder(&self, id: &str) -> Option<&GameFolder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn instance(&self, id: &str) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn instance_mut(&mut self, id: &str) -> Result<&mut Instance> {
        self.instances
            .iter_mut()
            .find(|i| i.id == id)
            .context(t!("tasks.instance_not_found"))
    }

    pub fn add_folder(
        &mut self,
        name: &str,
        root: PathBuf,
        isolation: IsolationMode,
    ) -> Result<&GameFolder> {
        if name.trim().is_empty() {
            bail!("{}", t!("core.instances.game_folder_name_cannot_be_empty"));
        }
        let root = if root.is_absolute() {
            root
        } else {
            std::env::current_dir()?.join(root)
        };
        if self.folders.iter().any(|f| f.root == root) {
            bail!("{}", t!("core.instances.this_game_folder_has_already_been"));
        }
        std::fs::create_dir_all(root.join("versions"))?;
        let mut folder = GameFolder::new(name.trim(), root);
        folder.isolation = isolation;
        self.folders.push(folder);
        Ok(self.folders.last().unwrap())
    }

    pub fn remove_folder(&mut self, id: &str) -> Result<()> {
        let before = self.instances.len();
        self.instances.retain(|i| i.folder_id != id);
        self.folders.retain(|f| f.id != id);
        if self.folders.is_empty() && before > 0 {
            // Removing the last folder is allowed; instances belonging to it
            // were removed from the store but their files stay on disk.
        }
        Ok(())
    }

    pub fn add_instance(&mut self, instance: Instance) -> Result<String> {
        if instance.name.trim().is_empty() {
            bail!("{}", t!("core.instances.instance_name_cannot_be_empty"));
        }
        if self.folder(&instance.folder_id).is_none() {
            bail!("{}", t!("core.instances.the_instance_s_game_folder_does"));
        }
        if self
            .instances
            .iter()
            .any(|i| i.folder_id == instance.folder_id && i.name == instance.name)
        {
            bail!(
                "{}",
                t!("core.instances.an_instance_with_that_name_already")
            );
        }
        let id = instance.id.clone();
        self.instances.push(instance);
        Ok(id)
    }

    pub fn rename_instance(&mut self, id: &str, new_name: &str) -> Result<()> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            bail!("{}", t!("core.instances.instance_name_cannot_be_empty"));
        }
        let folder_id = self
            .instance(id)
            .context(t!("tasks.instance_not_found"))?
            .folder_id
            .clone();
        if self
            .instances
            .iter()
            .any(|i| i.id != id && i.folder_id == folder_id && i.name == new_name)
        {
            bail!(
                "{}",
                t!("core.instances.an_instance_with_that_name_already")
            );
        }
        self.instance_mut(id)?.name = new_name.to_string();
        Ok(())
    }

    /// Duplicate an instance record and its isolated game directory if any.
    pub fn copy_instance(&mut self, id: &str, new_name: &str) -> Result<String> {
        let source = self
            .instance(id)
            .context(t!("tasks.instance_not_found"))?
            .clone();
        let folder = self
            .folder(&source.folder_id)
            .context(t!("tasks.game_folder_not_found"))?
            .clone();
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            bail!("{}", t!("core.instances.new_instance_name_cannot_be_empty"));
        }
        if self
            .instances
            .iter()
            .any(|i| i.folder_id == source.folder_id && i.name == trimmed)
        {
            bail!(
                "{}",
                t!("core.instances.an_instance_with_that_name_already")
            );
        }
        let mut copy = source.clone();
        let mut next_id = format!("instance-{}", now_millis());
        let mut suffix = 1u32;
        while self.instances.iter().any(|i| i.id == next_id) {
            next_id = format!("instance-{}-{suffix}", now_millis());
            suffix += 1;
        }
        copy.id = next_id;
        copy.name = trimmed.to_string();
        copy.created_at = now_millis() as i64;
        copy.last_played = None;
        // If the source has an isolated directory, give the copy its own
        // version directory so the two instances never share saves.
        let source_dir = source.game_dir(&folder);
        if source_dir != folder.root && source_dir.is_dir() {
            let stamp = now_millis();
            let new_version_id = format!("{}-copy-{stamp}", source.version_id);
            let version_dir = source.version_dir(&folder);
            if let Some(loader) = &mut copy.loader
                && loader.profile_version_id == source.version_id
            {
                loader.profile_version_id = new_version_id.clone();
            }
            if version_dir.is_dir() && version_dir != source_dir {
                let new_version_dir = folder.versions_dir().join(&new_version_id);
                copy_dir_safe(&version_dir, &new_version_dir)?;
            }
            copy.version_id = new_version_id;
            let dest_dir = copy.game_dir(&folder);
            if dest_dir != source_dir {
                copy_dir_safe(&source_dir, &dest_dir)?;
            }
        }
        let new_id = copy.id.clone();
        self.instances.push(copy);
        Ok(new_id)
    }

    /// Delete an instance record. Returns the list of paths that were moved to
    /// the trash folder inside the game folder (`<root>/.qelvo-trash`).
    pub fn delete_instance(&mut self, id: &str, remove_files: bool) -> Result<Vec<PathBuf>> {
        let instance = self
            .instance(id)
            .context(t!("tasks.instance_not_found"))?
            .clone();
        let folder = self
            .folder(&instance.folder_id)
            .context(t!("tasks.game_folder_not_found"))?
            .clone();
        self.instances.retain(|i| i.id != id);
        let mut moved = Vec::new();
        if remove_files {
            let dir = instance.game_dir(&folder);
            if dir != folder.root && dir.is_dir() {
                let target = move_to_trash(&dir, &folder.root, &instance.version_id)?;
                moved.push(target);
            }
            // Also move the version folder only when no other instance uses it.
            let version_dir = instance.version_dir(&folder);
            let used_elsewhere = self
                .instances
                .iter()
                .any(|i| i.folder_id == folder.id && i.version_id == instance.version_id);
            if !used_elsewhere && version_dir.is_dir() {
                moved.push(move_to_trash(
                    &version_dir,
                    &folder.root,
                    &format!("version-{}", instance.version_id),
                )?);
            }
        }
        Ok(moved)
    }

    /// Generate a launch script into the instance's game directory.
    pub fn write_launch_script(
        &self,
        instance_id: &str,
        script: &str,
        windows: bool,
    ) -> Result<PathBuf> {
        let instance = self
            .instance(instance_id)
            .context(t!("tasks.instance_not_found"))?;
        let folder = self
            .folder(&instance.folder_id)
            .context(t!("tasks.game_folder_not_found"))?;
        let dir = instance.game_dir(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(if windows {
            t!("core.instances.launch_game_bat")
        } else {
            t!("core.instances.launch_game_sh")
        });
        if !path.starts_with(&folder.root) {
            bail!(
                "{}",
                t!("core.instances.launch_script_path_escapes_the_game")
            );
        }
        atomic_write(&path, script.as_bytes())?;
        #[cfg(unix)]
        if !windows {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path)?.permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms)?;
        }
        Ok(path)
    }

    /// Clean log files (`logs/` and crash reports) for an instance.
    pub fn clean_logs(&self, instance_id: &str) -> Result<usize> {
        let instance = self
            .instance(instance_id)
            .context(t!("tasks.instance_not_found"))?;
        let folder = self
            .folder(&instance.folder_id)
            .context(t!("tasks.game_folder_not_found"))?;
        let game_dir = instance.game_dir(folder);
        let mut removed = 0usize;
        let logs = game_dir.join("logs");
        if logs.is_dir() {
            for entry in std::fs::read_dir(&logs)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_file()
                    && !safe_relative_path(&entry.file_name().to_string_lossy()).is_err()
                {
                    std::fs::remove_file(&path)?;
                    removed += 1;
                }
            }
            let _ = std::fs::remove_dir_all(logs.join("latest.log"));
        }
        let crash_dir = game_dir.join("crash-reports");
        if crash_dir.is_dir() {
            for entry in std::fs::read_dir(&crash_dir)? {
                let path = entry?.path();
                if path.is_file() {
                    std::fs::remove_file(&path)?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    /// Import an existing version folder from disk as an instance.
    pub fn import_version_dir(&mut self, folder_id: &str, version_id: &str) -> Result<String> {
        let folder = self
            .folder(folder_id)
            .context(t!("tasks.game_folder_not_found"))?
            .clone();
        let rel = safe_relative_path(version_id)?;
        let json_path = safe_join(
            &folder.versions_dir(),
            &format!("{}/{version_id}.json", rel.to_string_lossy()),
        )?;
        let bytes = std::fs::read(&json_path).with_context(|| {
            t!(
                "core.instances.version_json_not_found",
                arg0 = (json_path.display())
            )
        })?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let base = value
            .get("inheritsFrom")
            .and_then(|v| v.as_str())
            .unwrap_or(version_id)
            .to_string();
        let main_class = value
            .get("mainClass")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let loader = if version_id.contains("fabric") {
            Some(LoaderInfo {
                kind: LoaderKind::Fabric,
                version: version_id.to_string(),
                profile_version_id: version_id.to_string(),
                parent_version: base.clone(),
                additional_components: vec![],
            })
        } else if version_id.contains("forge") && main_class.contains("neoforge") {
            Some(LoaderInfo {
                kind: LoaderKind::NeoForge,
                version: version_id.to_string(),
                profile_version_id: version_id.to_string(),
                parent_version: base.clone(),
                additional_components: vec![],
            })
        } else if version_id.contains("forge") {
            Some(LoaderInfo {
                kind: LoaderKind::Forge,
                version: version_id.to_string(),
                profile_version_id: version_id.to_string(),
                parent_version: base.clone(),
                additional_components: vec![],
            })
        } else if version_id.contains("quilt") {
            Some(LoaderInfo {
                kind: LoaderKind::Quilt,
                version: version_id.to_string(),
                profile_version_id: version_id.to_string(),
                parent_version: base.clone(),
                additional_components: vec![],
            })
        } else {
            None
        };
        let mut instance = Instance::new(version_id, version_id, folder_id);
        instance.base_version = base;
        if let Some(loader) = loader {
            instance.kind = Some(InstanceKind::Modded);
            instance.loader = Some(loader);
        }
        self.add_instance(instance)
    }

    /// All instances sorted by last played (most recent first).
    pub fn recent_instances(&self) -> Vec<&Instance> {
        let mut list: Vec<&Instance> = self.instances.iter().collect();
        list.sort_by(|a, b| {
            b.last_played
                .unwrap_or(0)
                .cmp(&a.last_played.unwrap_or(0))
                .then_with(|| a.name.cmp(&b.name))
        });
        list
    }
}

fn move_to_trash(source: &Path, root: &Path, label: &str) -> Result<PathBuf> {
    let trash = root.join(".qelvo-trash");
    std::fs::create_dir_all(&trash)?;
    let safe_label = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let target = trash.join(format!("{}-{}", safe_label, now_millis()));
    std::fs::rename(source, &target).or_else(|_| {
        copy_dir_safe(source, &target)?;
        std::fs::remove_dir_all(source)?;
        Ok::<(), anyhow::Error>(())
    })?;
    Ok(target)
}

/// Recursively copy a directory while refusing symlinks and unsafe entries.
pub fn copy_dir_safe(source: &Path, dest: &Path) -> Result<()> {
    if !source.is_dir() {
        bail!(
            "{}",
            t!(
                "core.instances.source_directory_does_not_exist",
                arg0 = (source.display())
            )
        );
    }
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let rel = safe_relative_path(&name.to_string_lossy())?;
        let target = dest.join(rel);
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            // Skip symlinks rather than following them outside the source.
            continue;
        }
        if meta.is_dir() {
            copy_dir_safe(&path, &target)?;
        } else if meta.is_file() {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qelvo-inst-{name}-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn isolation_modes_choose_game_directory() {
        let root = PathBuf::from("/games/mc");
        let mut folder = GameFolder::new("默认", root.clone());
        let vanilla = Instance::new("原版", "1.21", &folder.id);
        let mut modded = Instance::new("模组", "fabric-1.21", &folder.id);
        modded.loader = Some(LoaderInfo {
            kind: LoaderKind::Fabric,
            version: "0.16".into(),
            profile_version_id: "fabric-1.21".into(),
            parent_version: "1.21".into(),
            additional_components: vec![],
        });
        folder.isolation = IsolationMode::None;
        assert_eq!(vanilla.game_dir(&folder), root);
        assert_eq!(modded.game_dir(&folder), root);
        folder.isolation = IsolationMode::All;
        assert_eq!(modded.game_dir(&folder), root.join("versions/fabric-1.21"));
        assert_eq!(vanilla.game_dir(&folder), root.join("versions/1.21"));
        folder.isolation = IsolationMode::ModdedOnly;
        assert_eq!(vanilla.game_dir(&folder), root);
        assert_eq!(modded.game_dir(&folder), root.join("versions/fabric-1.21"));
        assert_eq!(
            modded.version_dir(&folder),
            root.join("versions/fabric-1.21")
        );
    }

    #[test]
    fn store_manages_folders_instances_rename_copy_delete() {
        let root = temp_root("store");
        let mut store = InstanceStore::default();
        let folder_id = store
            .add_folder("测试文件夹", root.join("mc"), IsolationMode::All)
            .unwrap()
            .id
            .clone();
        assert!(
            store
                .add_folder("重复", root.join("mc"), IsolationMode::All)
                .is_err()
        );
        let mut inst = Instance::new("生存", "1.21", &folder_id);
        inst.overrides.debug_log = Some(true);
        let id = store.add_instance(inst).unwrap();
        assert!(
            store
                .add_instance(Instance::new("生存", "1.21", &folder_id))
                .is_err()
        );
        store.rename_instance(&id, "生存世界").unwrap();
        assert_eq!(store.instance(&id).unwrap().name, "生存世界");
        // Write a marker in the isolated game directory and copy the instance.
        let folder = store.folder(&folder_id).unwrap().clone();
        let dir = store.instance(&id).unwrap().game_dir(&folder);
        std::fs::create_dir_all(dir.join("saves/world")).unwrap();
        std::fs::write(dir.join("saves/world/level.dat"), b"data").unwrap();
        let copy_id = store.copy_instance(&id, "生存副本").unwrap();
        let copy = store.instance(&copy_id).unwrap().clone();
        let copy_dir = copy.game_dir(&folder);
        assert_ne!(dir, copy_dir);
        assert_eq!(
            std::fs::read(copy_dir.join("saves/world/level.dat")).unwrap(),
            b"data"
        );
        assert_eq!(copy.overrides.debug_log, Some(true));
        // Delete moves files to trash inside the game folder.
        store.delete_instance(&copy_id, true).unwrap();
        assert!(!copy_dir.exists());
        assert!(root.join("mc/.qelvo-trash").is_dir());
        assert!(store.instance(&copy_id).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn launch_script_write_and_clean_logs() {
        let root = temp_root("script");
        let mut store = InstanceStore::default();
        let folder_id = store
            .add_folder("测试", root.join("mc"), IsolationMode::None)
            .unwrap()
            .id
            .clone();
        let id = store
            .add_instance(Instance::new("原版", "1.21", &folder_id))
            .unwrap();
        let folder = store.folder(&folder_id).unwrap().clone();
        let dir = store.instance(&id).unwrap().game_dir(&folder);
        let script = store
            .write_launch_script(&id, "#!/bin/sh\njava -version\n", false)
            .unwrap();
        assert!(script.is_file());
        assert_eq!(script.parent().unwrap(), dir);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(dir.join("logs/latest.log"), b"log").unwrap();
        std::fs::create_dir_all(dir.join("crash-reports")).unwrap();
        std::fs::write(dir.join("crash-reports/crash.txt"), b"crash").unwrap();
        assert_eq!(store.clean_logs(&id).unwrap(), 2);
        assert!(!dir.join("logs/latest.log").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
