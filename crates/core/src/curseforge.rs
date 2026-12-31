//! CurseForge API client. Requires a user-supplied API key; without one every
//! operation returns an explicit blocked error and no request is made.

use crate::domains::is_official_https_url;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const API_BASE: &str = "https://api.curseforge.com/v1";
pub const API_KEY_ENV: &str = "QELVO_CURSEFORGE_API_KEY";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u32)]
pub enum ClassId {
    Mods = 6,
    Modpacks = 4471,
    ResourcePacks = 12,
    Shaders = 6552,
    Worlds = 17,
}

impl ClassId {
    pub fn label(self) -> String {
        match self {
            Self::Mods => t!("manage.mods"),
            Self::Modpacks => t!("download.modpack"),
            Self::ResourcePacks => t!("manage.resourcepacks"),
            Self::Shaders => t!("download.shader"),
            Self::Worlds => t!("manage.worlds"),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeMod {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: u64,
    #[serde(default, rename = "classId")]
    pub class_id: u32,
    #[serde(default)]
    pub categories: Vec<CurseForgeCategory>,
    #[serde(default)]
    pub links: Option<CurseForgeLinks>,
    #[serde(default)]
    pub logo: Option<CurseForgeLogo>,
    #[serde(default)]
    pub date_modified: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeCategory {
    pub id: u32,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeLinks {
    #[serde(default)]
    pub website_url: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeLogo {
    #[serde(default)]
    pub thumbnail_url: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeModFile {
    pub id: u32,
    #[serde(default, rename = "modId")]
    pub mod_id: u32,
    #[serde(default)]
    pub display_name: String,
    pub file_name: String,
    #[serde(default)]
    pub release_type: u32,
    #[serde(default)]
    pub file_date: String,
    #[serde(default)]
    pub file_length: u64,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CurseForgeHash>,
    #[serde(default)]
    pub dependencies: Vec<CurseForgeDependency>,
    #[serde(default)]
    pub game_versions: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeHash {
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub algo: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeDependency {
    #[serde(default, rename = "modId")]
    pub mod_id: u32,
    #[serde(default, rename = "fileId")]
    pub file_id: Option<u32>,
    #[serde(default, rename = "relationType")]
    pub relation_type: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeSearchResponse {
    #[serde(default)]
    pub data: Vec<CurseForgeMod>,
    #[serde(default)]
    pub pagination: Option<CurseForgePagination>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgePagination {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub page_size: u32,
    #[serde(default)]
    pub result_count: u32,
    #[serde(default)]
    pub total_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CurseForgeFilesResponse {
    #[serde(default)]
    pub data: Vec<CurseForgeModFile>,
}

pub fn sha1_hash(file: &CurseForgeModFile) -> Option<&str> {
    // algo 1 = SHA1, 2 = MD5 in the CurseForge API.
    file.hashes
        .iter()
        .find(|h| h.algo == 1)
        .map(|h| h.value.as_str())
}

pub fn file_download_url(file: &CurseForgeModFile) -> Result<&str> {
    let url = file
        .download_url
        .as_deref()
        .filter(|u| !u.is_empty())
        .context(t!("core.curseforge.curseforge_file_has_no_direct_download"))?;
    if !is_official_https_url(url) {
        bail!(
            "{}",
            t!(
                "core.curseforge.security_restriction_rejected_non_official_https",
                url = (url)
            )
        );
    }
    Ok(url)
}

pub struct CurseForgeClient {
    http: reqwest::Client,
    api_key: String,
    base: String,
}

impl CurseForgeClient {
    /// Create a client. Returns an explicit blocked error when no API key is
    /// configured. Never falls back to another project's key.
    pub fn new(http: reqwest::Client, api_key: Option<&str>) -> Result<Self> {
        let key = api_key
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                std::env::var(API_KEY_ENV)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            });
        let Some(api_key) = key else {
            bail!(
                "{}",
                t!(
                    "core.curseforge.blocked_curseforge_requires_your_own_api",
                    API_KEY_ENV = (API_KEY_ENV)
                )
            );
        };
        Ok(Self {
            http,
            api_key,
            base: API_BASE.to_string(),
        })
    }

    pub fn with_base(
        http: reqwest::Client,
        api_key: Option<&str>,
        base: impl Into<String>,
    ) -> Result<Self> {
        let mut client = Self::new(http, api_key)?;
        client.base = base.into();
        Ok(client)
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        let url = format!("{}{}", self.base.trim_end_matches('/'), path);
        let response = self
            .http
            .get(&url)
            .header("x-api-key", &self.api_key)
            .header("Accept", "application/json")
            .query(query)
            .send()
            .await
            .with_context(|| {
                t!(
                    "core.curseforge.could_not_connect_to_curseforge",
                    path = (path)
                )
            })?;
        let status = response.status();
        if status.as_u16() == 403 || status.as_u16() == 401 {
            bail!(
                "{}",
                t!(
                    "core.curseforge.curseforge_api_key_is_invalid_or",
                    status = (status)
                )
            );
        }
        if !status.is_success() {
            bail!(
                "{}",
                t!(
                    "core.curseforge.curseforge_returned_http",
                    status = (status),
                    path = (path)
                )
            );
        }
        response.json().await.with_context(|| {
            t!(
                "core.curseforge.could_not_parse_curseforge_response",
                path = (path)
            )
        })
    }

    pub async fn search(
        &self,
        query: &str,
        class_id: ClassId,
        game_version: Option<&str>,
        page_size: u32,
        index: u32,
    ) -> Result<CurseForgeSearchResponse> {
        self.search_with_filters(query, class_id, game_version, None, 2, page_size, index)
            .await
    }

    /// Search with an optional numeric category id and a CurseForge sort field
    /// (2 popularity, 3 last updated, 6 total downloads by official docs).
    #[allow(clippy::too_many_arguments)]
    pub async fn search_with_filters(
        &self,
        query: &str,
        class_id: ClassId,
        game_version: Option<&str>,
        category_id: Option<u32>,
        sort_field: u32,
        page_size: u32,
        index: u32,
    ) -> Result<CurseForgeSearchResponse> {
        let mut params = vec![
            ("gameId", "432".to_string()),
            ("classId", (class_id as u32).to_string()),
            ("searchFilter", query.to_string()),
            ("sortField", sort_field.to_string()),
            ("sortOrder", "desc".to_string()),
            ("index", index.to_string()),
            ("pageSize", page_size.clamp(1, 50).to_string()),
        ];
        if let Some(version) = game_version {
            params.push(("gameVersion", version.to_string()));
        }
        if let Some(category) = category_id {
            params.push(("categoryId", category.to_string()));
        }
        self.get_json("/mods/search", &params).await
    }

    pub async fn mod_files(
        &self,
        mod_id: u32,
        game_version: Option<&str>,
    ) -> Result<Vec<CurseForgeModFile>> {
        let mut params = Vec::new();
        if let Some(version) = game_version {
            params.push(("gameVersion", version.to_string()));
        }
        let response: CurseForgeFilesResponse = self
            .get_json(&format!("/mods/{mod_id}/files"), &params)
            .await?;
        Ok(response.data)
    }

    pub async fn file(&self, mod_id: u32, file_id: u32) -> Result<CurseForgeModFile> {
        #[derive(Deserialize)]
        struct Wrapper {
            data: CurseForgeModFile,
        }
        let response: Wrapper = self
            .get_json(&format!("/mods/{mod_id}/files/{file_id}"), &[])
            .await?;
        Ok(response.data)
    }

    /// Resolve required dependencies recursively by modId/fileId.
    pub async fn resolve_dependencies(
        &self,
        root_files: &[CurseForgeModFile],
    ) -> Result<Vec<CurseForgeModFile>> {
        let mut result: Vec<CurseForgeModFile> = Vec::new();
        let mut seen_files: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut pending: Vec<CurseForgeModFile> = root_files.to_vec();
        while let Some(file) = pending.pop() {
            if !seen_files.insert(file.id) {
                continue;
            }
            // relationType 3 = RequiredDependency.
            for dep in file.dependencies.iter().filter(|d| d.relation_type == 3) {
                if dep.mod_id == 0 || seen_files.contains(&dep.file_id.unwrap_or(0)) {
                    continue;
                }
                let dep_file = if let Some(file_id) = dep.file_id {
                    self.file(dep.mod_id, file_id).await?
                } else {
                    let files = self.mod_files(dep.mod_id, None).await?;
                    match files.into_iter().next() {
                        Some(f) => f,
                        None => bail!(
                            "{}",
                            t!(
                                "core.curseforge.dependency_mod_has_no_available_file",
                                arg0 = (dep.mod_id)
                            )
                        ),
                    }
                };
                pending.push(dep_file);
            }
            result.push(file);
        }
        result.reverse();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_api_key_is_explicitly_blocked() {
        let error = match CurseForgeClient::new(reqwest::Client::new(), None) {
            Ok(_) => panic!("expected blocked"),
            Err(e) => e,
        };
        assert!(error.to_string().contains("API key"));
        assert!(error.to_string().contains("QELVO_CURSEFORGE_API_KEY"));
        assert!(CurseForgeClient::new(reqwest::Client::new(), Some("   ")).is_err());
        assert!(CurseForgeClient::new(reqwest::Client::new(), Some("my-key")).is_ok());
    }

    #[test]
    fn validates_download_url_and_sha1_hash() {
        let mut file: CurseForgeModFile = serde_json::from_value(serde_json::json!({
            "id": 1,
            "modId": 2,
            "file_name": "mod.jar",
            "download_url": "https://edge.forgecdn.net/files/1/2/mod.jar",
            "hashes": [{"value":"abc","algo":1},{"value":"def","algo":2}]
        }))
        .unwrap();
        assert_eq!(
            file_download_url(&file).unwrap(),
            "https://edge.forgecdn.net/files/1/2/mod.jar"
        );
        assert_eq!(sha1_hash(&file), Some("abc"));
        file.download_url = Some("http://edge.forgecdn.net/file.jar".into());
        assert!(file_download_url(&file).is_err());
        file.download_url = Some("https://evil.example/file.jar".into());
        assert!(file_download_url(&file).is_err());
        file.download_url = None;
        assert!(file_download_url(&file).is_err());
    }
}
