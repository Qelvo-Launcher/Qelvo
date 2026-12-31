//! Modrinth API client: search, project details, versions, dependency
//! resolution and verified downloads.

use crate::domains::is_official_https_url;
use crate::download::{
    CancellationToken, DownloadItem, DownloadOptions, DownloadSummary, download_all,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub const API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct SearchHit {
    pub project_id: String,
    #[serde(default)]
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub date_modified: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct SearchResponse {
    #[serde(default)]
    pub hits: Vec<SearchHit>,
    #[serde(default)]
    pub offset: u32,
    #[serde(default)]
    pub limit: u32,
    #[serde(default)]
    pub total_hits: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ModrinthFileHashes {
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ModrinthFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub hashes: ModrinthFileHashes,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ModrinthDependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub dependency_type: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ModrinthVersion {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDependency>,
    #[serde(default)]
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub downloads: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ModrinthProject {
    pub id: String,
    #[serde(default)]
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub license: Option<serde_json::Value>,
    #[serde(default)]
    pub date_modified: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
    World,
    Datapack,
}

impl ProjectType {
    pub fn api_type(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::World => "world",
            Self::Datapack => "datapack",
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Mod => t!("manage.mods"),
            Self::Modpack => t!("download.modpack"),
            Self::ResourcePack => t!("manage.resourcepacks"),
            Self::Shader => t!("download.shader"),
            Self::World => t!("manage.worlds"),
            Self::Datapack => t!("worlds.datapacks"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortIndex {
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl SortIndex {
    fn as_str(self) -> &'static str {
        match self {
            Self::Relevance => "relevance",
            Self::Downloads => "downloads",
            Self::Follows => "follows",
            Self::Newest => "newest",
            Self::Updated => "updated",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SearchQuery {
    pub query: String,
    pub project_type: ProjectType,
    pub game_version: Option<String>,
    pub loader: Option<String>,
    pub category: Option<String>,
    pub sort: SortIndex,
    pub page: u32,
    pub page_size: u32,
}

impl SearchQuery {
    pub fn new(project_type: ProjectType) -> Self {
        Self {
            query: String::new(),
            project_type,
            game_version: None,
            loader: None,
            category: None,
            sort: SortIndex::Relevance,
            page: 0,
            page_size: 20,
        }
    }

    /// Build the `/search` query parameters including facets.
    pub fn to_query_pairs(&self) -> Vec<(String, String)> {
        let mut facets: Vec<String> = Vec::new();
        facets.push(format!(
            "[\"project_type:{}\"]",
            self.project_type.api_type()
        ));
        if let Some(version) = &self.game_version {
            facets.push(format!("[\"versions:{}\"]", facet_escape(version)));
        }
        if let Some(loader) = &self.loader {
            facets.push(format!("[\"categories:{}\"]", facet_escape(loader)));
        }
        if let Some(category) = &self.category {
            facets.push(format!("[\"categories:{}\"]", facet_escape(category)));
        }
        let page_size = self.page_size.clamp(1, 100);
        let offset = self.page.saturating_mul(page_size);
        vec![
            ("query".into(), self.query.clone()),
            ("facets".into(), format!("[{}]", facets.join(","))),
            ("index".into(), self.sort.as_str().to_string()),
            ("offset".into(), offset.to_string()),
            ("limit".into(), page_size.to_string()),
        ]
    }
}

fn facet_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Chinese name search status. Modrinth projects do not expose licensed
/// Chinese localized titles through the API; displaying machine-translated
/// names would require a licensed translation database, so the feature is
/// marked blocked instead of silently returning inaccurate results.
pub fn chinese_name_search_status() -> String {
    t!("core.modrinth.blocked_the_official_modrinth_api_does")
}

pub struct ModrinthClient {
    http: reqwest::Client,
    base: String,
}

impl ModrinthClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            base: API_BASE.to_string(),
        }
    }

    pub fn with_base(http: reqwest::Client, base: impl Into<String>) -> Self {
        Self {
            http,
            base: base.into(),
        }
    }

    fn user_agent() -> String {
        format!("Qelvo/{} (Minecraft launcher)", env!("CARGO_PKG_VERSION"))
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        let url = format!("{}{}", self.base.trim_end_matches('/'), path);
        let mut request = self.http.get(&url).header("User-Agent", Self::user_agent());
        if !query.is_empty() {
            request = request.query(query);
        }
        let response = request
            .send()
            .await
            .with_context(|| t!("core.modrinth.could_not_connect_to_modrinth", path = (path)))?;
        let status = response.status();
        if !status.is_success() {
            bail!(
                "{}",
                t!(
                    "core.modrinth.modrinth_returned_http",
                    status = (status),
                    path = (path)
                )
            );
        }
        response.json::<T>().await.with_context(|| {
            t!(
                "core.modrinth.could_not_parse_modrinth_response",
                path = (path)
            )
        })
    }

    pub async fn search(&self, query: &SearchQuery) -> Result<SearchResponse> {
        let url = format!("{}/search", self.base.trim_end_matches('/'));
        let pairs = query.to_query_pairs();
        let owned_pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let response = self
            .http
            .get(&url)
            .header("User-Agent", Self::user_agent())
            .query(&owned_pairs)
            .send()
            .await
            .context(t!("core.modrinth.could_not_connect_to_modrinth_search"))?;
        let status = response.status();
        if !status.is_success() {
            bail!(
                "{}",
                t!(
                    "core.modrinth.modrinth_search_returned_http",
                    status = (status)
                )
            );
        }
        response
            .json()
            .await
            .context(t!("core.modrinth.could_not_parse_modrinth_search_response"))
    }

    pub async fn project(&self, id_or_slug: &str) -> Result<ModrinthProject> {
        let id = sanitize_path_segment(id_or_slug)?;
        self.get_json::<ModrinthProject>(&format!("/project/{id}"), &[])
            .await
    }

    pub async fn versions(&self, id_or_slug: &str) -> Result<Vec<ModrinthVersion>> {
        let id = sanitize_path_segment(id_or_slug)?;
        self.get_json::<Vec<ModrinthVersion>>(&format!("/project/{id}/version"), &[])
            .await
    }

    pub async fn version(&self, version_id: &str) -> Result<ModrinthVersion> {
        let id = sanitize_path_segment(version_id)?;
        self.get_json::<ModrinthVersion>(&format!("/version/{id}"), &[])
            .await
    }

    pub async fn versions_by_ids(&self, ids: &[String]) -> Result<Vec<ModrinthVersion>> {
        let ids_json = serde_json::to_string(ids)?;
        let url = format!("{}/versions", self.base.trim_end_matches('/'));
        let response = self
            .http
            .get(url)
            .header("User-Agent", Self::user_agent())
            .query(&[("ids", ids_json)])
            .send()
            .await
            .context(t!("core.modrinth.could_not_connect_to_modrinth_2"))?;
        if !response.status().is_success() {
            bail!(
                "{}",
                t!(
                    "core.modrinth.modrinth_returned_http_2",
                    arg0 = (response.status())
                )
            );
        }
        response
            .json()
            .await
            .context(t!("core.modrinth.could_not_parse_modrinth_version_list"))
    }

    /// Filter versions by game version and loader. `date_published` is already
    /// newest-first from the API but we sort defensively.
    pub fn filter_versions(
        versions: Vec<ModrinthVersion>,
        game_version: Option<&str>,
        loader: Option<&str>,
        project_type: ProjectType,
    ) -> Vec<ModrinthVersion> {
        let loader = loader.map(|l| l.to_ascii_lowercase());
        let mut filtered: Vec<ModrinthVersion> = versions
            .into_iter()
            .filter(|v| game_version.is_none_or(|gv| v.game_versions.iter().any(|v| v == gv)))
            .filter(|v| match &loader {
                Some(loader)
                    if project_type == ProjectType::Mod || project_type == ProjectType::Modpack =>
                {
                    v.loaders.iter().any(|l| l.eq_ignore_ascii_case(loader))
                }
                _ => true,
            })
            .collect();
        filtered.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        filtered
    }

    /// Resolve required dependencies recursively, returning the versions in
    /// install order (dependencies before dependents). Cycles are skipped.
    pub async fn resolve_dependencies(
        &self,
        root_versions: &[ModrinthVersion],
        game_version: Option<&str>,
        loader: Option<&str>,
        project_type: ProjectType,
    ) -> Result<Vec<ModrinthVersion>> {
        let mut ordered: Vec<ModrinthVersion> = Vec::new();
        let mut visited_projects: HashSet<String> = HashSet::new();
        let mut pending: Vec<ModrinthVersion> = root_versions.to_vec();
        let mut visited_versions: HashSet<String> = HashSet::new();
        while let Some(version) = pending.pop() {
            if !visited_versions.insert(version.id.clone()) {
                continue;
            }
            let required: Vec<&ModrinthDependency> = version
                .dependencies
                .iter()
                .filter(|d| d.dependency_type == "required")
                .collect();
            let mut resolved_any = false;
            for dep in required {
                if let Some(version_id) = &dep.version_id {
                    if visited_versions.contains(version_id) {
                        continue;
                    }
                    if let Ok(dep_version) = self.version(version_id).await
                        && visited_projects.insert(dep_version.project_id.clone())
                    {
                        pending.push(dep_version);
                        resolved_any = true;
                    }
                } else if let Some(project_id) = &dep.project_id {
                    if !visited_projects.insert(project_id.clone()) {
                        continue;
                    }
                    let versions = self.versions(project_id).await?;
                    let filtered =
                        Self::filter_versions(versions, game_version, loader, project_type);
                    if let Some(chosen) = filtered.into_iter().next() {
                        pending.push(chosen);
                        resolved_any = true;
                    } else {
                        bail!(
                            "{}",
                            t!(
                                "core.modrinth.dependency_project_has_no_file_for",
                                project_id = (project_id)
                            )
                        );
                    }
                }
            }
            let _ = resolved_any;
            ordered.push(version);
        }
        // Root versions must come last; dependencies were pushed earlier.
        ordered.reverse();
        Ok(ordered)
    }

    /// Build download items for a version's primary files, ensuring every URL
    /// is HTTPS and belongs to an official host and has a SHA-1 hash.
    pub fn version_download_items(
        version: &ModrinthVersion,
        target_dir: &Path,
    ) -> Result<Vec<DownloadItem>> {
        let primary: Vec<&ModrinthFile> = if version.files.iter().any(|f| f.primary) {
            version.files.iter().filter(|f| f.primary).collect()
        } else {
            version.files.iter().collect()
        };
        if primary.is_empty() {
            bail!(
                "{}",
                t!("core.modrinth.this_version_has_no_downloadable_files")
            );
        }
        let mut items = Vec::new();
        for file in primary {
            if !is_official_https_url(&file.url)
                && !file.url.starts_with("https://cdn.modrinth.com/")
            {
                bail!(
                    "{}",
                    t!(
                        "core.modrinth.security_restriction_rejected_non_official_https",
                        arg0 = (file.url)
                    )
                );
            }
            if file.hashes.sha1.is_empty() && file.hashes.sha512.is_empty() {
                bail!(
                    "{}",
                    t!(
                        "core.modrinth.refusing_to_download_a_file_without",
                        arg0 = (file.filename)
                    )
                );
            }
            if file.filename.contains('/')
                || file.filename.contains('\\')
                || file.filename.contains("..")
                || file.filename.trim().is_empty()
            {
                bail!(
                    "{}",
                    t!("core.modrinth.unsafe_file_name", arg0 = (file.filename))
                );
            }
            let safe_name = crate::paths::sanitize_file_name(&file.filename);
            let dest = target_dir.join(&safe_name);
            let mut item = DownloadItem::new(file.url.clone(), dest, file.hashes.sha1.clone())
                .with_size(file.size)
                .with_label(format!("{} {}", version.name, file.filename));
            if file.hashes.sha1.is_empty() {
                item.sha256 = Some(
                    file.hashes
                        .sha512
                        .get(..64)
                        .unwrap_or(&file.hashes.sha512)
                        .to_string(),
                );
            }
            items.push(item);
        }
        Ok(items)
    }

    pub async fn download_versions(
        &self,
        versions: &[ModrinthVersion],
        target_dir: &Path,
        options: &DownloadOptions,
        token: &CancellationToken,
    ) -> Result<DownloadSummary> {
        let mut items = Vec::new();
        for version in versions {
            items.extend(Self::version_download_items(version, target_dir)?);
        }
        Ok(download_all(&self.http, items, options, token, None).await)
    }
}

pub fn sanitize_path_segment(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        || trimmed.contains("..")
    {
        bail!(
            "{}",
            t!("core.modrinth.invalid_project_identifier", value = (value))
        );
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn sample_version(id: &str, project: &str) -> ModrinthVersion {
        ModrinthVersion {
            id: id.into(),
            project_id: project.into(),
            name: format!("Version {id}"),
            version_number: "1.0".into(),
            version_type: "release".into(),
            game_versions: vec!["1.21".into()],
            loaders: vec!["fabric".into()],
            dependencies: vec![],
            files: vec![ModrinthFile {
                url: "https://cdn.modrinth.com/data/abc/versions/1/file.jar".into(),
                filename: "file.jar".into(),
                hashes: ModrinthFileHashes {
                    sha1: "0123456789abcdef0123456789abcdef01234567".into(),
                    sha512: String::new(),
                },
                size: 3,
                primary: true,
            }],
            date_published: "2024-01-01T00:00:00Z".into(),
            downloads: 10,
        }
    }

    #[test]
    fn builds_search_query_with_facets_and_pagination() {
        let mut query = SearchQuery::new(ProjectType::Mod);
        query.query = "sodium".into();
        query.game_version = Some("1.21".into());
        query.loader = Some("fabric".into());
        query.page = 2;
        query.page_size = 20;
        let pairs = query.to_query_pairs();
        let map: std::collections::HashMap<_, _> = pairs.into_iter().collect();
        assert_eq!(map.get("query").map(String::as_str), Some("sodium"));
        assert_eq!(map.get("offset").map(String::as_str), Some("40"));
        assert_eq!(map.get("limit").map(String::as_str), Some("20"));
        let facets = map.get("facets").unwrap();
        let parsed: serde_json::Value = serde_json::from_str(facets).unwrap();
        let groups = parsed.as_array().unwrap();
        assert!(groups.iter().any(|g| {
            g.as_array()
                .is_some_and(|inner| inner.iter().any(|v| v == "project_type:mod"))
        }));
        assert!(groups.iter().any(|g| {
            g.as_array()
                .is_some_and(|inner| inner.iter().any(|v| v == "versions:1.21"))
        }));
        assert!(groups.iter().any(|g| {
            g.as_array()
                .is_some_and(|inner| inner.iter().any(|v| v == "categories:fabric"))
        }));
    }

    #[test]
    fn filters_versions_and_builds_verified_downloads() {
        let mut newer = sample_version("v2", "p");
        newer.date_published = "2024-06-01T00:00:00Z".into();
        let mut older = sample_version("v1", "p");
        older.game_versions = vec!["1.20.1".into()];
        let filtered = ModrinthClient::filter_versions(
            vec![older.clone(), newer.clone()],
            Some("1.21"),
            Some("fabric"),
            ProjectType::Mod,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "v2");
        let items = ModrinthClient::version_download_items(&newer, Path::new("/tmp/mods")).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].dest, PathBuf::from("/tmp/mods/file.jar"));
        assert_eq!(items[0].sha1, "0123456789abcdef0123456789abcdef01234567");

        let mut evil = newer.clone();
        evil.files[0].url = "http://evil.example/file.jar".into();
        assert!(ModrinthClient::version_download_items(&evil, Path::new("/tmp")).is_err());
        evil.files[0].url = "https://example.com/file.jar".into();
        assert!(ModrinthClient::version_download_items(&evil, Path::new("/tmp")).is_err());
        let mut no_hash = newer.clone();
        no_hash.files[0].hashes.sha1.clear();
        assert!(ModrinthClient::version_download_items(&no_hash, Path::new("/tmp")).is_err());
        let mut traversal = newer.clone();
        traversal.files[0].filename = "../../etc/passwd".into();
        assert!(ModrinthClient::version_download_items(&traversal, Path::new("/tmp")).is_err());
    }

    #[test]
    fn chinese_search_is_explicitly_blocked() {
        assert!(chinese_name_search_status().contains("not supported"));
    }

    #[test]
    fn validates_path_segments() {
        assert_eq!(sanitize_path_segment("sodium").unwrap(), "sodium");
        assert!(sanitize_path_segment("../x").is_err());
        assert!(sanitize_path_segment("a/b").is_err());
        assert!(sanitize_path_segment("").is_err());
    }

    struct MockServer {
        base: String,
        handle: tokio::task::JoinHandle<()>,
    }
    impl Drop for MockServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }
    impl MockServer {
        async fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let handle = tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else {
                        break;
                    };
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 4096];
                        let Ok(n) = socket.read(&mut buf).await else {
                            return;
                        };
                        let request = String::from_utf8_lossy(&buf[..n]).to_string();
                        let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                        let body = if path.starts_with("/search") {
                            let hits = vec![sample_hit("sodium")];
                            serde_json::json!({"hits": hits, "offset": 0, "limit": 20, "total_hits": 1}).to_string()
                        } else if path.starts_with("/project/fabric-api/version") {
                            serde_json::json!([version_json("dep1", "fabric-api", vec![])])
                                .to_string()
                        } else if path.starts_with("/version/dep1") {
                            version_json("dep1", "fabric-api", vec![]).to_string()
                        } else if path.starts_with("/version/root") {
                            version_json("root", "sodium", vec![serde_json::json!({"version_id": null, "project_id": "fabric-api", "dependency_type": "required"})]).to_string()
                        } else if path.starts_with("/version/missing") {
                            // 404
                            let response = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = socket.write_all(response.as_bytes()).await;
                            return;
                        } else {
                            serde_json::json!({"id": "sodium", "title": "Sodium", "project_type": "mod"}).to_string()
                        };
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = socket.write_all(response.as_bytes()).await;
                    });
                }
            });
            Self {
                base: format!("http://127.0.0.1:{port}"),
                handle,
            }
        }
    }

    fn sample_hit(slug: &str) -> serde_json::Value {
        serde_json::json!({
            "project_id": "AANobbMI",
            "slug": slug,
            "title": "Sodium",
            "description": "Fast rendering",
            "project_type": "mod",
            "author": "jellysquid3",
            "categories": ["optimization"],
            "downloads": 1000,
            "follows": 50,
            "versions": ["1.21"]
        })
    }

    fn version_json(id: &str, project: &str, deps: Vec<serde_json::Value>) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "project_id": project,
            "name": id,
            "version_number": "1.0",
            "version_type": "release",
            "game_versions": ["1.21"],
            "loaders": ["fabric"],
            "dependencies": deps,
            "files": [{
                "url": "https://cdn.modrinth.com/data/x/file.jar",
                "filename": "file.jar",
                "hashes": {"sha1": "0123456789abcdef0123456789abcdef01234567", "sha512": ""},
                "size": 10,
                "primary": true
            }],
            "date_published": "2024-01-01T00:00:00Z",
            "downloads": 5
        })
    }

    #[tokio::test]
    async fn search_project_and_versions_use_api() {
        let server = MockServer::start().await;
        let client = ModrinthClient::with_base(reqwest::Client::new(), &server.base);
        let mut query = SearchQuery::new(ProjectType::Mod);
        query.query = "sodium".into();
        let results = client.search(&query).await.unwrap();
        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.hits[0].title, "Sodium");
        let project = client.project("sodium").await.unwrap();
        assert_eq!(project.title, "Sodium");
        let versions = client.versions("fabric-api").await.unwrap();
        assert_eq!(versions.len(), 1);
        assert!(client.project("../bad").await.is_err());
    }

    #[tokio::test]
    async fn dependency_resolution_installs_required_dependencies() {
        let server = MockServer::start().await;
        let client = ModrinthClient::with_base(reqwest::Client::new(), &server.base);
        let root = client.version("root").await.unwrap();
        let ordered = client
            .resolve_dependencies(&[root], Some("1.21"), Some("fabric"), ProjectType::Mod)
            .await
            .unwrap();
        let ids: Vec<&str> = ordered.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, vec!["dep1", "root"]);
    }
}
