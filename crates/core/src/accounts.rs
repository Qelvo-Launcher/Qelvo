//! Accounts: Microsoft device-code login, Xbox Live/XSTS, Minecraft services,
//! refresh, offline accounts and authlib-injector server management.
//!
//! The Microsoft flow follows the official device authorization grant:
//! Microsoft OAuth device code → Xbox Live → XSTS → Minecraft services →
//! entitlements (game ownership) → profile. No authentication bypass is
//! implemented. Tokens are redacted from all errors and never written to disk
//! by this module; callers persist refresh tokens in a system keyring.

use crate::logs::redact_exact;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const OFFICIAL_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
pub const OFFICIAL_TOKEN_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const OFFICIAL_XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const OFFICIAL_XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const OFFICIAL_MC_LOGIN_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const OFFICIAL_ENTITLEMENTS_URL: &str =
    "https://api.minecraftservices.com/entitlements/mcstore";
pub const OFFICIAL_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
pub const MICROSOFT_SCOPE: &str = "XboxLive.signin offline_access";
pub const CLIENT_ID_ENV: &str = "QELVO_MS_CLIENT_ID";

#[derive(Clone, Debug)]
pub struct MicrosoftEndpoints {
    pub device_code: String,
    pub token: String,
    pub xbl: String,
    pub xsts: String,
    pub mc_login: String,
    pub entitlements: String,
    pub profile: String,
}

impl Default for MicrosoftEndpoints {
    fn default() -> Self {
        Self {
            device_code: OFFICIAL_DEVICE_CODE_URL.into(),
            token: OFFICIAL_TOKEN_URL.into(),
            xbl: OFFICIAL_XBL_URL.into(),
            xsts: OFFICIAL_XSTS_URL.into(),
            mc_login: OFFICIAL_MC_LOGIN_URL.into(),
            entitlements: OFFICIAL_ENTITLEMENTS_URL.into(),
            profile: OFFICIAL_PROFILE_URL.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    #[serde(default)]
    pub verification_uri: String,
    #[serde(default)]
    pub expires_in: u64,
    #[serde(default)]
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

impl DeviceCodeResponse {
    pub fn verification_url(&self) -> &str {
        if self.verification_uri.is_empty() {
            "https://microsoft.com/devicelogin"
        } else {
            &self.verification_uri
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct OAuthTokens {
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub expires_in: u64,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub id_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevicePoll {
    Pending,
    SlowDown,
    Success(OAuthTokens),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthErrorKind {
    ApplicationNotApproved,
    InvalidClientId,
    NoXboxAccount,
    ChildAccount,
    CountryUnavailable,
    AdultVerificationRequired,
    XboxBanned,
    GameNotOwned,
    NoMinecraftProfile,
    DeviceCodeExpired,
    DeviceCodeDenied,
    Network,
    ServerResponse,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct AuthError {
    pub kind: AuthErrorKind,
    pub detail: String,
}

impl AuthError {
    pub fn new(kind: AuthErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub fn title(&self) -> String {
        match self.kind {
            AuthErrorKind::ApplicationNotApproved => {
                t!("core.accounts.microsoft_app_is_not_approved_for")
            }
            AuthErrorKind::InvalidClientId => t!("core.accounts.invalid_client_id"),
            AuthErrorKind::NoXboxAccount => t!("core.accounts.this_microsoft_account_has_no_xbox"),
            AuthErrorKind::ChildAccount => {
                t!("core.accounts.child_account_restricted_by_parental_controls")
            }
            AuthErrorKind::CountryUnavailable => {
                t!("core.accounts.xbox_live_is_unavailable_in_this")
            }
            AuthErrorKind::AdultVerificationRequired => {
                t!("core.accounts.adult_verification_required")
            }
            AuthErrorKind::XboxBanned => t!("core.accounts.xbox_account_is_banned"),
            AuthErrorKind::GameNotOwned => t!("core.accounts.this_microsoft_account_does_not_own"),
            AuthErrorKind::NoMinecraftProfile => {
                t!("core.accounts.this_microsoft_account_has_no_minecraft")
            }
            AuthErrorKind::DeviceCodeExpired => t!("runtime.device_code_expired"),
            AuthErrorKind::DeviceCodeDenied => t!("core.accounts.sign_in_was_cancelled"),
            AuthErrorKind::Network => t!("core.accounts.network_connection_failed"),
            AuthErrorKind::ServerResponse => {
                t!("core.accounts.microsoft_returned_an_unexpected_response")
            }
            AuthErrorKind::Unknown => t!("core.accounts.sign_in_failed"),
        }
        .to_string()
    }

    pub fn explanation(&self) -> String {
        match self.kind {
            AuthErrorKind::ApplicationNotApproved => {
                t!("core.accounts.this_app_has_not_been_approved")
            }
            AuthErrorKind::InvalidClientId => {
                t!("core.accounts.the_microsoft_client_id_read_by")
            }
            AuthErrorKind::NoXboxAccount => {
                t!("core.accounts.this_microsoft_account_has_not_created")
            }
            AuthErrorKind::ChildAccount => {
                t!("core.accounts.this_is_a_minor_account_microsoft")
            }
            AuthErrorKind::CountryUnavailable => {
                t!("core.accounts.xbox_live_is_not_available_in")
            }
            AuthErrorKind::AdultVerificationRequired => {
                t!("core.accounts.some_regions_such_as_south_korea")
            }
            AuthErrorKind::XboxBanned => {
                t!("core.accounts.this_xbox_account_is_currently_banned")
            }
            AuthErrorKind::GameNotOwned => {
                t!("core.accounts.this_microsoft_account_does_not_own_2")
            }
            AuthErrorKind::NoMinecraftProfile => {
                t!("core.accounts.this_account_has_not_created_a")
            }
            AuthErrorKind::DeviceCodeExpired => {
                t!("runtime.the_device_code_has_expired_and")
            }
            AuthErrorKind::DeviceCodeDenied => {
                t!("core.accounts.the_user_declined_the_authorization_request")
            }
            AuthErrorKind::Network => t!("core.accounts.could_not_connect_to_the_microsoft"),
            AuthErrorKind::ServerResponse => {
                t!("core.accounts.microsoft_returned_a_response_that_could")
            }
            AuthErrorKind::Unknown => {
                t!("core.accounts.an_unrecognized_error_occurred_during_sign")
            }
        }
    }

    pub fn solution(&self) -> String {
        match self.kind {
            AuthErrorKind::ApplicationNotApproved => {
                t!("core.accounts.ask_the_app_owner_to_request")
            }
            AuthErrorKind::InvalidClientId => {
                t!("core.accounts.check_the_client_id_in_settings")
            }
            AuthErrorKind::NoXboxAccount => t!("core.accounts.sign_in_to_https_www_xbox"),
            AuthErrorKind::ChildAccount => {
                t!("core.accounts.ask_a_parent_to_grant_permission")
            }
            AuthErrorKind::CountryUnavailable => {
                t!("core.accounts.check_the_account_s_region_setting")
            }
            AuthErrorKind::AdultVerificationRequired => {
                t!("core.accounts.complete_adult_verification_as_prompted_by")
            }
            AuthErrorKind::XboxBanned => t!("core.accounts.check_the_ban_details_at_https"),
            AuthErrorKind::GameNotOwned => {
                t!("core.accounts.make_sure_this_account_owns_java")
            }
            AuthErrorKind::NoMinecraftProfile => {
                t!("core.accounts.sign_in_at_https_www_minecraft")
            }
            AuthErrorKind::DeviceCodeExpired => t!("core.accounts.click_get_a_new_code_and"),
            AuthErrorKind::DeviceCodeDenied => {
                t!("core.accounts.start_sign_in_again_and_click")
            }
            AuthErrorKind::Network => {
                t!("core.accounts.check_the_network_connection_proxy_settings")
            }
            AuthErrorKind::ServerResponse => {
                t!("core.accounts.try_again_later_if_this_keeps")
            }
            AuthErrorKind::Unknown => t!("core.accounts.try_again_and_check_the_logs"),
        }
    }

    pub fn user_message(&self) -> String {
        t!(
            "core.accounts.solution",
            arg0 = (self.title()),
            arg1 = (self.explanation()),
            arg2 = (self.solution())
        )
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            t!(
                "core.accounts.display_error",
                message = (self.user_message()),
                detail = (self.detail)
            )
        )
    }
}

impl std::error::Error for AuthError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MinecraftAccount {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub xuid: String,
    #[serde(default)]
    pub user_type: String,
    #[serde(default)]
    pub skin_model: String,
    #[serde(default)]
    pub skins: Vec<SkinInfo>,
    #[serde(default)]
    pub capes: Vec<CapeInfo>,
    #[serde(default)]
    pub offline: bool,
    #[serde(default)]
    pub authlib_server: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkinInfo {
    pub id: String,
    pub state: String,
    pub url: String,
    pub variant: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapeInfo {
    pub id: String,
    pub state: String,
    pub url: String,
    #[serde(default)]
    pub alias: String,
}

impl MinecraftAccount {
    pub fn public_clone(&self) -> Self {
        let mut copy = self.clone();
        copy.access_token.clear();
        copy.refresh_token.clear();
        copy
    }
}

#[derive(Clone)]
pub struct MicrosoftAuth {
    client: reqwest::Client,
    endpoints: MicrosoftEndpoints,
    client_id: String,
}

impl MicrosoftAuth {
    pub fn new(
        client: reqwest::Client,
        endpoints: MicrosoftEndpoints,
        client_id: impl Into<String>,
    ) -> Self {
        Self {
            client,
            endpoints,
            client_id: client_id.into().trim().to_string(),
        }
    }

    pub fn official(client: reqwest::Client, client_id: impl Into<String>) -> Self {
        Self::new(client, MicrosoftEndpoints::default(), client_id)
    }

    fn require_client_id(&self) -> std::result::Result<&str, AuthError> {
        if self.client_id.is_empty() || self.client_id.contains("YOUR_") {
            Err(AuthError::new(
                AuthErrorKind::InvalidClientId,
                t!("core.accounts.microsoft_client_id_is_not_configured"),
            ))
        } else {
            Ok(&self.client_id)
        }
    }

    /// Step 1: request a device code. The UI shows `user_code` in large type
    /// with buttons to copy it and open `verification_url()`.
    pub async fn start_device_code(&self) -> std::result::Result<DeviceCodeResponse, AuthError> {
        let client_id = self.require_client_id()?;
        let response = self
            .client
            .post(&self.endpoints.device_code)
            .form(&[("client_id", client_id), ("scope", MICROSOFT_SCOPE)])
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.failed_to_request_device_code", e = (e)),
                )
            })?;
        let status = response.status();
        let body: Value = response.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!(
                    "core.accounts.could_not_parse_device_code_response",
                    e = (e)
                ),
            )
        })?;
        if !status.is_success() {
            let code = body.get("error").and_then(Value::as_str).unwrap_or("");
            let desc = body
                .get("error_description")
                .and_then(Value::as_str)
                .unwrap_or("");
            return Err(classify_oauth_error(status.as_u16(), code, desc));
        }
        serde_json::from_value(body).map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.device_code_field_missing", e = (e)),
            )
        })
    }

    /// Step 2: poll the token endpoint once. Callers wait `interval` seconds
    /// between polls, adding 5 seconds on `SlowDown`.
    pub async fn poll_device_code(
        &self,
        device_code: &str,
    ) -> std::result::Result<DevicePoll, AuthError> {
        let client_id = self.require_client_id()?;
        let response = self
            .client
            .post(&self.endpoints.token)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", device_code),
            ])
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.failed_to_poll_for_token", e = (e)),
                )
            })?;
        let status = response.status();
        let body: Value = response.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.could_not_parse_token_response", e = (e)),
            )
        })?;
        if status.is_success() {
            let tokens: OAuthTokens = serde_json::from_value(body).map_err(|e| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.token_field_missing", e = (e)),
                )
            })?;
            return Ok(DevicePoll::Success(tokens));
        }
        let code = body.get("error").and_then(Value::as_str).unwrap_or("");
        match code {
            "authorization_pending" => Ok(DevicePoll::Pending),
            "slow_down" => Ok(DevicePoll::SlowDown),
            "expired_token" => Err(AuthError::new(
                AuthErrorKind::DeviceCodeExpired,
                code.to_string(),
            )),
            "authorization_declined" | "access_denied" => Err(AuthError::new(
                AuthErrorKind::DeviceCodeDenied,
                code.to_string(),
            )),
            _ => {
                let desc = body
                    .get("error_description")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Err(classify_oauth_error(status.as_u16(), code, desc))
            }
        }
    }

    /// Exchange a Microsoft OAuth token (from device code or refresh) for a
    /// Minecraft account, verifying Xbox Live, XSTS, game ownership and profile.
    pub async fn complete_login(
        &self,
        msa_access_token: &str,
        refresh_token: &str,
    ) -> std::result::Result<MinecraftAccount, AuthError> {
        // 1. Xbox Live user authentication.
        let xbl_body = json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={msa_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        });
        let xbl_resp = self
            .client
            .post(&self.endpoints.xbl)
            .header("x-xbl-contract-version", "1")
            .header("Accept", "application/json")
            .json(&xbl_body)
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.xbox_live_authentication_failed", e = (e)),
                )
            })?;
        let xbl_status = xbl_resp.status();
        let xbl_json: Value = xbl_resp.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.could_not_parse_xbox_live_response", e = (e)),
            )
        })?;
        if !xbl_status.is_success() {
            return Err(classify_xbox_error(xbl_status.as_u16(), &xbl_json));
        }
        let xbl_token = xbl_json
            .get("Token")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.xbox_live_response_is_missing_token"),
                )
            })?;
        let uhs = xbl_json
            .pointer("/DisplayClaims/xui/0/uhs")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.xbox_live_response_is_missing_uhs"),
                )
            })?
            .to_string();

        // 2. XSTS authorization for Minecraft services.
        let xsts_body = json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        });
        let xsts_resp = self
            .client
            .post(&self.endpoints.xsts)
            .header("x-xbl-contract-version", "1")
            .header("Accept", "application/json")
            .json(&xsts_body)
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.xsts_authorization_failed", e = (e)),
                )
            })?;
        let xsts_status = xsts_resp.status();
        let xsts_json: Value = xsts_resp.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.could_not_parse_xsts_response", e = (e)),
            )
        })?;
        if !xsts_status.is_success() {
            return Err(classify_xbox_error(xsts_status.as_u16(), &xsts_json));
        }
        let xsts_token = xsts_json
            .get("Token")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.xsts_response_is_missing_token"),
                )
            })?;
        let xsts_uhs = xsts_json
            .pointer("/DisplayClaims/xui/0/uhs")
            .and_then(Value::as_str)
            .unwrap_or(&uhs)
            .to_string();

        // 3. Minecraft services login with the Xbox identity token.
        let login_body = json!({
            "identityToken": format!("XBL3.0 x={xsts_uhs};{xsts_token}")
        });
        let login_resp = self
            .client
            .post(&self.endpoints.mc_login)
            .header("Accept", "application/json")
            .json(&login_body)
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.minecraft_login_failed", e = (e)),
                )
            })?;
        let login_status = login_resp.status();
        let login_json: Value = login_resp.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!(
                    "core.accounts.could_not_parse_minecraft_login_response",
                    e = (e)
                ),
            )
        })?;
        if !login_status.is_success() {
            return Err(classify_minecraft_error(login_status.as_u16(), &login_json));
        }
        let mc_token = login_json
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.minecraft_login_response_is_missing_access"),
                )
            })?
            .to_string();

        // 4. Check game ownership via entitlements.
        let ent_resp = self
            .client
            .get(&self.endpoints.entitlements)
            .header("Authorization", format!("Bearer {mc_token}"))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.failed_to_check_game_ownership", e = (e)),
                )
            })?;
        let ent_status = ent_resp.status();
        let ent_json: Value = ent_resp.json().await.unwrap_or_else(|_| json!({}));
        if !ent_status.is_success() {
            return Err(classify_minecraft_error(ent_status.as_u16(), &ent_json));
        }
        let owned = ent_json
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items.iter().any(|item| {
                    item.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|name| {
                            name == "game_minecraft"
                                || name == "product_minecraft"
                                || name.starts_with("game_")
                        })
                })
            })
            .unwrap_or(false);
        if !owned {
            return Err(AuthError::new(
                AuthErrorKind::GameNotOwned,
                t!("core.accounts.entitlements_mcstore_did_not_return_minecraft"),
            ));
        }

        // 5. Read the Minecraft profile (username, UUID, skins, capes).
        let profile_resp = self
            .client
            .get(&self.endpoints.profile)
            .header("Authorization", format!("Bearer {mc_token}"))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.failed_to_read_minecraft_profile", e = (e)),
                )
            })?;
        let profile_status = profile_resp.status();
        let profile_json: Value = profile_resp.json().await.unwrap_or_else(|_| json!({}));
        if !profile_status.is_success() {
            if profile_status.as_u16() == 404 {
                return Err(AuthError::new(
                    AuthErrorKind::NoMinecraftProfile,
                    t!("core.accounts.get_minecraft_profile_returned_404"),
                ));
            }
            return Err(classify_minecraft_error(
                profile_status.as_u16(),
                &profile_json,
            ));
        }
        let id = profile_json
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.minecraft_profile_is_missing_id"),
                )
            })?
            .to_string();
        let name = profile_json
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AuthError::new(
                    AuthErrorKind::ServerResponse,
                    t!("core.accounts.minecraft_profile_is_missing_name"),
                )
            })?
            .to_string();
        let mut skins = Vec::new();
        if let Some(list) = profile_json.get("skins").and_then(Value::as_array) {
            for skin in list {
                skins.push(SkinInfo {
                    id: skin
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    state: skin
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    url: skin
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    variant: skin
                        .get("variant")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }
        let mut capes = Vec::new();
        if let Some(list) = profile_json.get("capes").and_then(Value::as_array) {
            for cape in list {
                capes.push(CapeInfo {
                    id: cape
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    state: cape
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    url: cape
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    alias: cape
                        .get("alias")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }
        let _ = refresh_token;
        Ok(MinecraftAccount {
            username: name,
            uuid: id,
            access_token: mc_token,
            refresh_token: refresh_token.to_string(),
            xuid: xsts_uhs,
            user_type: "msa".into(),
            skin_model: String::new(),
            skins,
            capes,
            offline: false,
            authlib_server: None,
        })
    }

    /// Full login from a fresh device code token.
    pub async fn login_with_oauth(
        &self,
        tokens: &OAuthTokens,
    ) -> std::result::Result<MinecraftAccount, AuthError> {
        self.complete_login(&tokens.access_token, &tokens.refresh_token)
            .await
    }

    /// Refresh the Microsoft OAuth token, then re-run the chain to obtain a
    /// fresh Minecraft access token.
    pub async fn refresh(
        &self,
        refresh_token: &str,
    ) -> std::result::Result<MinecraftAccount, AuthError> {
        let client_id = self.require_client_id()?;
        let response = self
            .client
            .post(&self.endpoints.token)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", client_id),
                ("refresh_token", refresh_token),
                ("scope", MICROSOFT_SCOPE),
            ])
            .send()
            .await
            .map_err(|e| {
                AuthError::new(
                    AuthErrorKind::Network,
                    t!("core.accounts.failed_to_refresh_token", e = (e)),
                )
            })?;
        let status = response.status();
        let body: Value = response.json().await.map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.could_not_parse_refresh_response", e = (e)),
            )
        })?;
        if !status.is_success() {
            let code = body.get("error").and_then(Value::as_str).unwrap_or("");
            let desc = body
                .get("error_description")
                .and_then(Value::as_str)
                .unwrap_or("");
            return Err(classify_oauth_error(status.as_u16(), code, desc));
        }
        let tokens: OAuthTokens = serde_json::from_value(body).map_err(|e| {
            AuthError::new(
                AuthErrorKind::ServerResponse,
                t!("core.accounts.refresh_token_field_missing", e = (e)),
            )
        })?;
        let new_refresh = if tokens.refresh_token.is_empty() {
            refresh_token.to_string()
        } else {
            tokens.refresh_token.clone()
        };
        self.complete_login(&tokens.access_token, &new_refresh)
            .await
    }
}

fn classify_oauth_error(status: u16, error: &str, description: &str) -> AuthError {
    let detail = format!("{status} {error}: {description}");
    let lower = description.to_ascii_lowercase();
    if lower.contains("aadsts700016")
        || lower.contains("application") && lower.contains("not found")
    {
        AuthError::new(AuthErrorKind::ApplicationNotApproved, detail)
    } else if lower.contains("aadsts7000222") || lower.contains("invalid_client") {
        AuthError::new(AuthErrorKind::InvalidClientId, detail)
    } else if lower.contains("aadsts65001")
        || lower.contains("aadsts90094")
        || lower.contains("consent")
    {
        AuthError::new(AuthErrorKind::ApplicationNotApproved, detail)
    } else if error == "invalid_grant" {
        AuthError::new(AuthErrorKind::DeviceCodeExpired, detail)
    } else if status >= 500 {
        AuthError::new(AuthErrorKind::ServerResponse, detail)
    } else {
        AuthError::new(AuthErrorKind::Unknown, detail)
    }
}

fn classify_xbox_error(status: u16, body: &Value) -> AuthError {
    let xerr = body
        .get("XErr")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .unwrap_or_default();
    let detail = format!("HTTP {status} XErr {xerr}");
    match xerr {
        2148916233 => AuthError::new(AuthErrorKind::NoXboxAccount, detail),
        2148916235 => AuthError::new(AuthErrorKind::CountryUnavailable, detail),
        2148916236 | 2148916237 => AuthError::new(AuthErrorKind::AdultVerificationRequired, detail),
        2148916238 => AuthError::new(AuthErrorKind::ChildAccount, detail),
        _ => {
            let message = body.get("Message").and_then(Value::as_str).unwrap_or("");
            let lower = message.to_ascii_lowercase();
            if lower.contains("ban") {
                AuthError::new(AuthErrorKind::XboxBanned, detail)
            } else if lower.contains("child") {
                AuthError::new(AuthErrorKind::ChildAccount, detail)
            } else if lower.contains("country") {
                AuthError::new(AuthErrorKind::CountryUnavailable, detail)
            } else {
                AuthError::new(AuthErrorKind::ServerResponse, format!("{detail} {message}"))
            }
        }
    }
}

fn classify_minecraft_error(status: u16, body: &Value) -> AuthError {
    let error = body.get("error").and_then(Value::as_str).unwrap_or("");
    let message = body
        .get("errorMessage")
        .and_then(Value::as_str)
        .unwrap_or("");
    let detail = format!("HTTP {status} {error} {message}");
    let lower = format!("{error} {message}").to_ascii_lowercase();
    if lower.contains("not entitled") || lower.contains("licen") || status == 403 {
        AuthError::new(AuthErrorKind::GameNotOwned, detail)
    } else if lower.contains("banned") {
        AuthError::new(AuthErrorKind::XboxBanned, detail)
    } else if status == 404 {
        AuthError::new(AuthErrorKind::NoMinecraftProfile, detail)
    } else if status >= 500 {
        AuthError::new(AuthErrorKind::ServerResponse, detail)
    } else {
        AuthError::new(AuthErrorKind::Unknown, detail)
    }
}

/// Error text with tokens masked, safe to show in UI or write to logs.
pub fn sanitized_error_text(error: &AuthError, secrets: &[String]) -> String {
    redact_exact(&error.to_string(), secrets)
}

// ---------------------------------------------------------------------------
// Offline accounts and UUIDs
// ---------------------------------------------------------------------------

/// Compute the standard offline UUID from a player name:
/// UUID v3 of `OfflinePlayer:<name>`, formatted with dashes.
pub fn offline_uuid(name: &str) -> String {
    use md5::{Digest as _, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut bytes = hasher.finalize();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

/// Validate a user-supplied UUID (with or without dashes) and return dashed form.
pub fn normalize_uuid(input: &str) -> Result<String> {
    let hex: String = input.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!(
            "{}",
            t!("core.accounts.invalid_uuid_format_expected_32_hexadecimal")
        );
    }
    let lower = hex.to_ascii_lowercase();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &lower[0..8],
        &lower[8..12],
        &lower[12..16],
        &lower[16..20],
        &lower[20..32]
    ))
}

/// Create an offline account, with a custom UUID if supplied.
pub fn create_offline_account(
    username: &str,
    custom_uuid: Option<&str>,
) -> Result<MinecraftAccount> {
    let username = username.trim();
    if username.is_empty() {
        bail!("{}", t!("core.accounts.offline_username_cannot_be_empty"));
    }
    if username.chars().count() > 16 {
        bail!(
            "{}",
            t!("core.accounts.offline_username_cannot_exceed_16_characters")
        );
    }
    let uuid = match custom_uuid {
        Some(custom) if !custom.trim().is_empty() => normalize_uuid(custom)?,
        _ => offline_uuid(username),
    };
    Ok(MinecraftAccount {
        username: username.to_string(),
        uuid,
        access_token: String::new(),
        refresh_token: String::new(),
        xuid: String::new(),
        user_type: "legacy".into(),
        skin_model: String::new(),
        skins: Vec::new(),
        capes: Vec::new(),
        offline: true,
        authlib_server: None,
    })
}

// ---------------------------------------------------------------------------
// Authlib-injector servers (external authentication)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthlibServer {
    pub name: String,
    pub url: String,
}

/// Only HTTPS authlib servers are accepted unless the user explicitly marks
/// the entry as insecure; trailing slashes are normalized.
pub fn validate_authlib_url(input: &str, allow_insecure_http: bool) -> Result<String> {
    let trimmed = input.trim().trim_end_matches('/');
    let parsed =
        url::Url::parse(trimmed).context(t!("core.accounts.invalid_authentication_server_url"))?;
    match parsed.scheme() {
        "https" => {}
        "http" if allow_insecure_http => {}
        "http" => {
            bail!(
                "{}",
                t!("core.accounts.security_restriction_external_authentication_servers_must")
            )
        }
        other => bail!(
            "{}",
            t!("core.accounts.unsupported_protocol", other = (other))
        ),
    }
    if parsed.host_str().is_none() {
        bail!(
            "{}",
            t!("core.accounts.authentication_server_url_is_missing_a")
        );
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!(
            "{}",
            t!("core.accounts.authentication_server_url_must_not_contain")
        );
    }
    Ok(trimmed.to_string())
}

/// Fetch authlib-injector metadata, following the `X-Authlib-Injector-API-Location`
/// discovery header if present.
pub async fn fetch_authlib_metadata(
    client: &reqwest::Client,
    url: &str,
) -> Result<serde_json::Value> {
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .context(t!("core.accounts.could_not_connect_to_the_authentication"))?;
    if !response.status().is_success() {
        bail!(
            "{}",
            t!(
                "core.accounts.authentication_server_returned_http",
                arg0 = (response.status())
            )
        );
    }
    let api_location = response
        .headers()
        .get("X-Authlib-Injector-API-Location")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let body: serde_json::Value = response.json().await.context(t!(
        "core.accounts.authentication_server_metadata_is_not_valid"
    ))?;
    if body.get("meta").is_some() {
        return Ok(body);
    }
    if let Some(location) = api_location {
        let resolved = url::Url::parse(url)
            .and_then(|base| base.join(&location))
            .context(t!("core.accounts.could_not_parse_api_location"))?
            .to_string();
        let second = client
            .get(&resolved)
            .header("Accept", "application/json")
            .send()
            .await
            .context(t!(
                "core.accounts.could_not_connect_to_the_authentication_2"
            ))?;
        if !second.status().is_success() {
            bail!(
                "{}",
                t!(
                    "core.accounts.authentication_server_api_location_returned_http",
                    arg0 = (second.status())
                )
            );
        }
        return second.json().await.context(t!(
            "core.accounts.authentication_server_metadata_is_not_valid"
        ));
    }
    bail!(
        "{}",
        t!("core.accounts.response_is_not_authlib_injector_metadata")
    )
}

/// Authenticate against an authlib-injector (Yggdrasil) server using
/// username/password. The returned account carries the server URL so the
/// launcher can inject the authlib-injector agent at launch. Passwords and
/// tokens are never logged; server error messages are capped and redacted.
pub async fn authlib_authenticate(
    client: &reqwest::Client,
    server_url: &str,
    username: &str,
    password: &str,
    allow_insecure_http: bool,
) -> Result<MinecraftAccount> {
    let url = validate_authlib_url(server_url, allow_insecure_http)?;
    let username = username.trim();
    if username.is_empty() {
        bail!(
            "{}",
            t!("core.accounts.external_sign_in_username_cannot_be")
        );
    }
    if password.is_empty() {
        bail!(
            "{}",
            t!("core.accounts.external_sign_in_password_cannot_be")
        );
    }
    let endpoint = format!("{url}/authserver/authenticate");
    let payload = serde_json::json!({
        "agent": {"name": "Minecraft", "version": 1},
        "username": username,
        "password": password,
        "requestUser": false
    });
    let response = client
        .post(&endpoint)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .context(t!("core.accounts.could_not_connect_to_the_authentication"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let message = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("errorMessage")
                    .and_then(|m| m.as_str())
                    .map(String::from)
            })
            .map(|m| {
                let m: String = m.chars().take(200).collect();
                redact_exact(&m, &[password.to_string(), username.to_string()])
            })
            .unwrap_or_default();
        let code = status.as_u16();
        match code {
            403 => bail!(
                "{}",
                t!("core.accounts.external_sign_in_failed_incorrect_username")
            ),
            429 => bail!("{}", t!("core.accounts.external_sign_in_failed_too_many")),
            _ => bail!(
                "{}",
                t!(
                    "core.accounts.external_sign_in_failed_http",
                    code = (code),
                    message = (message)
                )
            ),
        }
    }
    let body: serde_json::Value = serde_json::from_str(&text).context(t!(
        "core.accounts.authentication_server_did_not_return_valid"
    ))?;
    let token = body
        .get("accessToken")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .context(t!(
            "core.accounts.authentication_server_did_not_return_accesstoken"
        ))?
        .to_string();
    let profile = body
        .get("selectedProfile")
        .and_then(serde_json::Value::as_object)
        .context(t!("core.accounts.this_account_has_no_available_game"))?;
    let name = profile
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(username)
        .to_string();
    let raw_uuid = profile
        .get("id")
        .and_then(serde_json::Value::as_str)
        .context(t!("core.accounts.authentication_server_did_not_return_a"))?;
    let uuid = normalize_uuid(raw_uuid)?;
    Ok(MinecraftAccount {
        username: name,
        uuid,
        access_token: token,
        refresh_token: String::new(),
        xuid: String::new(),
        user_type: "mojang".into(),
        skin_model: "classic".into(),
        skins: Vec::new(),
        capes: Vec::new(),
        offline: false,
        authlib_server: Some(url),
    })
}

/// Build the JVM argument that injects a user-supplied authlib-injector jar
/// for an external authentication server. The jar is untrusted input: only a
/// readable zip/jar header is accepted here; running it requires the explicit
/// path configured by the user in settings.
pub fn authlib_injector_arg(jar: &std::path::Path, server_url: &str) -> Result<String> {
    let url = validate_authlib_url(server_url, false)?;
    if !jar.is_file() {
        bail!(
            "{}",
            t!(
                "core.accounts.authlib_injector_jar_not_found_set",
                arg0 = (jar.display())
            )
        );
    }
    let bytes = std::fs::read(jar)
        .with_context(|| t!("core.accounts.could_not_read", arg0 = (jar.display())))?;
    if bytes.len() < 4 || &bytes[..2] != b"PK" {
        bail!("{}", t!("core.accounts.authlib_injector_jar_is_not_a"));
    }
    if bytes.len() > 64 * 1024 * 1024 {
        bail!("{}", t!("core.accounts.authlib_injector_jar_is_too_large"));
    }
    Ok(format!("-javaagent:{}={}", jar.display(), url))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AuthlibStore {
    pub servers: Vec<AuthlibServer>,
}

impl AuthlibStore {
    pub fn add(
        &mut self,
        name: &str,
        url: &str,
        allow_insecure_http: bool,
        microsoft_ownership_verified: bool,
    ) -> Result<&AuthlibServer> {
        if !microsoft_ownership_verified {
            bail!(
                "{}",
                t!("core.accounts.external_authentication_servers_or_offline_accounts")
            );
        }
        let url = validate_authlib_url(url, allow_insecure_http)?;
        let name = name.trim();
        if name.is_empty() {
            bail!(
                "{}",
                t!("core.accounts.authentication_server_name_cannot_be_empty")
            );
        }
        if self.servers.iter().any(|s| s.url == url) {
            bail!(
                "{}",
                t!("core.accounts.this_authentication_server_has_already_been")
            );
        }
        self.servers.push(AuthlibServer {
            name: name.to_string(),
            url,
        });
        Ok(self.servers.last().unwrap())
    }

    pub fn remove(&mut self, url: &str) -> bool {
        let before = self.servers.len();
        self.servers.retain(|s| s.url != url);
        self.servers.len() != before
    }

    pub fn load(path: &std::path::Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        crate::hash::atomic_write(path, &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[derive(Clone, Default)]
    struct MockConfig {
        token_mode: Arc<Mutex<String>>,
        xsts_xerr: Arc<Mutex<Option<u64>>>,
        entitlements_empty: Arc<Mutex<bool>>,
        profile_404: Arc<Mutex<bool>>,
        fail_xsts: Arc<Mutex<bool>>,
        requests: Arc<Mutex<Vec<String>>>,
        polls: Arc<AtomicUsize>,
    }

    struct MockMicrosoft {
        base: String,
        handle: tokio::task::JoinHandle<()>,
        config: MockConfig,
    }

    impl Drop for MockMicrosoft {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    impl MockMicrosoft {
        async fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let config = MockConfig::default();
            *config.token_mode.lock().unwrap() = "ok".into();
            let cfg = config.clone();
            let handle = tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else {
                        break;
                    };
                    let cfg = cfg.clone();
                    tokio::spawn(async move {
                        let mut buf = Vec::new();
                        let mut temp = [0u8; 1024];
                        let header_end;
                        loop {
                            let Ok(n) = socket.read(&mut temp).await else {
                                return;
                            };
                            if n == 0 {
                                return;
                            }
                            buf.extend_from_slice(&temp[..n]);
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = pos + 4;
                                break;
                            }
                        }
                        let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                        let content_length = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        while buf.len() < header_end + content_length {
                            let Ok(n) = socket.read(&mut temp).await else {
                                return;
                            };
                            if n == 0 {
                                break;
                            }
                            buf.extend_from_slice(&temp[..n]);
                        }
                        let body = String::from_utf8_lossy(&buf[header_end..]).to_string();
                        let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                        cfg.requests.lock().unwrap().push(format!("{path} {body}"));
                        let (status, json) = match path.as_str() {
                            "/devicecode" => (
                                200,
                                json!({
                                    "device_code": "dev-code-1",
                                    "user_code": "ABCD-EFGH",
                                    "verification_uri": "https://microsoft.com/devicelogin",
                                    "expires_in": 900,
                                    "interval": 5,
                                    "message": "To sign in, enter the code"
                                }),
                            ),
                            "/token" => {
                                let form: std::collections::HashMap<String, String> =
                                    url::form_urlencoded::parse(body.as_bytes())
                                        .map(|(k, v)| (k.into_owned(), v.into_owned()))
                                        .collect();
                                let grant =
                                    form.get("grant_type").map(String::as_str).unwrap_or("");
                                if grant.contains("device_code") {
                                    let n = cfg.polls.fetch_add(1, Ordering::SeqCst);
                                    if n == 0 {
                                        (
                                            400,
                                            json!({"error":"authorization_pending","error_description":"wait"}),
                                        )
                                    } else if cfg.token_mode.lock().unwrap().as_str() == "expired" {
                                        (
                                            400,
                                            json!({"error":"expired_token","error_description":"expired"}),
                                        )
                                    } else if cfg.token_mode.lock().unwrap().as_str() == "denied" {
                                        (
                                            400,
                                            json!({"error":"authorization_declined","error_description":"denied"}),
                                        )
                                    } else if cfg.token_mode.lock().unwrap().as_str()
                                        == "app_not_found"
                                    {
                                        (
                                            400,
                                            json!({"error":"invalid_request","error_description":"AADSTS700016: Application not found"}),
                                        )
                                    } else {
                                        (
                                            200,
                                            json!({"token_type":"Bearer","scope":MICROSOFT_SCOPE,"expires_in":3600,"access_token":"msa-access-1","refresh_token":"msa-refresh-1"}),
                                        )
                                    }
                                } else if grant == "refresh_token" {
                                    if cfg.token_mode.lock().unwrap().as_str() == "refresh_fail" {
                                        (
                                            400,
                                            json!({"error":"invalid_grant","error_description":"refresh expired"}),
                                        )
                                    } else {
                                        (
                                            200,
                                            json!({"token_type":"Bearer","scope":MICROSOFT_SCOPE,"expires_in":3600,"access_token":"msa-access-2","refresh_token":"msa-refresh-2"}),
                                        )
                                    }
                                } else {
                                    (
                                        400,
                                        json!({"error":"invalid_request","error_description":"bad grant"}),
                                    )
                                }
                            }
                            "/xbl" => (
                                200,
                                json!({
                                    "Token": "xbl-token",
                                    "DisplayClaims": {"xui": [{"uhs": "userhash123"}]}
                                }),
                            ),
                            "/xsts" => {
                                if let Some(xerr) = *cfg.xsts_xerr.lock().unwrap() {
                                    (401, json!({"XErr": xerr, "Message": "error"}))
                                } else if *cfg.fail_xsts.lock().unwrap() {
                                    (401, json!({"XErr": 0, "Message": "bad"}))
                                } else {
                                    (
                                        200,
                                        json!({
                                            "Token": "xsts-token",
                                            "DisplayClaims": {"xui": [{"uhs": "userhash123"}]}
                                        }),
                                    )
                                }
                            }
                            "/login" => (
                                200,
                                json!({"access_token":"mc-access-1","expires_in":86400,"token_type":"Bearer"}),
                            ),
                            "/entitlements" => {
                                if *cfg.entitlements_empty.lock().unwrap() {
                                    (200, json!({"items": [], "signature": "x", "keyId": "y"}))
                                } else {
                                    (
                                        200,
                                        json!({"items": [{"name":"game_minecraft","signature":"sig"}], "signature":"x", "keyId":"y"}),
                                    )
                                }
                            }
                            "/profile" => {
                                if *cfg.profile_404.lock().unwrap() {
                                    (
                                        404,
                                        json!({"error":"NotFound","errorMessage":"The server has not found anything matching the request URI"}),
                                    )
                                } else {
                                    (
                                        200,
                                        json!({
                                            "id":"069a79f444e94726a5befca90e38aaf5",
                                            "name":"Steve",
                                            "skins":[{"id":"s1","state":"ACTIVE","url":"https://textures.minecraft.net/texture/skin","variant":"CLASSIC"}],
                                            "capes":[{"id":"c1","state":"ACTIVE","url":"https://textures.minecraft.net/cape","alias":"Migrator"}]
                                        }),
                                    )
                                }
                            }
                            _ => (404, json!({"error":"not_found"})),
                        };
                        let body_str = json.to_string();
                        let response = format!(
                            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body_str.len(),
                            body_str
                        );
                        let _ = socket.write_all(response.as_bytes()).await;
                    });
                }
            });
            Self {
                base: format!("http://127.0.0.1:{port}"),
                handle,
                config,
            }
        }

        fn auth(&self) -> MicrosoftAuth {
            let endpoints = MicrosoftEndpoints {
                device_code: format!("{}/devicecode", self.base),
                token: format!("{}/token", self.base),
                xbl: format!("{}/xbl", self.base),
                xsts: format!("{}/xsts", self.base),
                mc_login: format!("{}/login", self.base),
                entitlements: format!("{}/entitlements", self.base),
                profile: format!("{}/profile", self.base),
            };
            MicrosoftAuth::new(
                reqwest::Client::new(),
                endpoints,
                "11111111-2222-3333-4444-555555555555",
            )
        }
    }

    #[tokio::test]
    async fn device_code_flow_and_mock_microsoft_login() {
        let mock = MockMicrosoft::start().await;
        let auth = mock.auth();
        let code = auth.start_device_code().await.unwrap();
        assert_eq!(code.user_code, "ABCD-EFGH");
        assert_eq!(code.interval, 5);
        assert_eq!(
            auth.poll_device_code("dev-code-1").await.unwrap(),
            DevicePoll::Pending
        );
        let DevicePoll::Success(tokens) = auth.poll_device_code("dev-code-1").await.unwrap() else {
            panic!("expected success");
        };
        assert_eq!(tokens.refresh_token, "msa-refresh-1");
        let account = auth.login_with_oauth(&tokens).await.unwrap();
        assert_eq!(account.username, "Steve");
        assert_eq!(account.uuid, "069a79f444e94726a5befca90e38aaf5");
        assert_eq!(account.access_token, "mc-access-1");
        assert_eq!(account.refresh_token, "msa-refresh-1");
        assert_eq!(account.xuid, "userhash123");
        assert_eq!(account.user_type, "msa");
        assert!(!account.offline);
        assert_eq!(account.skins.len(), 1);
        assert_eq!(account.capes.len(), 1);
        // Verify the chain actually sent the expected payload format.
        let requests = mock.config.requests.lock().unwrap().clone();
        assert!(
            requests
                .iter()
                .any(|r| r.starts_with("/xbl") && r.contains("\"RpsTicket\":\"d=msa-access-1\""))
        );
        assert!(
            requests
                .iter()
                .any(|r| r.starts_with("/xsts") && r.contains("rp://api.minecraftservices.com/"))
        );
        assert!(
            requests
                .iter()
                .any(|r| r.starts_with("/login") && r.contains("XBL3.0 x=userhash123;xsts-token"))
        );
        assert!(requests.iter().any(|r| r.starts_with("/entitlements")));
        assert!(requests.iter().any(|r| r.starts_with("/profile")));
    }

    #[tokio::test]
    async fn refresh_rotates_tokens_and_returns_new_account() {
        let mock = MockMicrosoft::start().await;
        let auth = mock.auth();
        let account = auth.refresh("msa-refresh-1").await.unwrap();
        assert_eq!(account.access_token, "mc-access-1");
        assert_eq!(account.refresh_token, "msa-refresh-2");
        assert!(
            mock.config
                .requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.starts_with("/token") && r.contains("grant_type=refresh_token"))
        );
    }

    #[tokio::test]
    async fn maps_device_code_errors_and_application_approval() {
        let mock = MockMicrosoft::start().await;
        let auth = mock.auth();
        auth.start_device_code().await.unwrap();
        // First poll always pending in mock.
        let _ = auth.poll_device_code("dev-code-1").await;
        // Second poll succeeds by default; switch modes to test errors.
        *mock.config.token_mode.lock().unwrap() = "expired".into();
        let error = auth.poll_device_code("dev-code-1").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::DeviceCodeExpired);
        assert!(error.solution().contains("Get a new code"));
        *mock.config.token_mode.lock().unwrap() = "denied".into();
        let error = auth.poll_device_code("dev-code-1").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::DeviceCodeDenied);
        *mock.config.token_mode.lock().unwrap() = "app_not_found".into();
        assert!(auth.start_device_code().await.is_ok()); // device code endpoint doesn't use token_mode
        let error = auth.poll_device_code("x").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::ApplicationNotApproved);
    }

    #[test]
    fn missing_client_id_is_explicit_placeholder_error() {
        let auth = MicrosoftAuth::official(reqwest::Client::new(), "");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let error = runtime.block_on(auth.start_device_code()).unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::InvalidClientId);
        assert!(error.solution().contains("QELVO_MS_CLIENT_ID"));
        let auth = MicrosoftAuth::official(reqwest::Client::new(), "YOUR_CLIENT_ID");
        let error = runtime.block_on(auth.start_device_code()).unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::InvalidClientId);
    }

    #[tokio::test]
    async fn maps_xbox_ownership_and_profile_errors() {
        let mock = MockMicrosoft::start().await;
        let auth = mock.auth();
        *mock.config.xsts_xerr.lock().unwrap() = Some(2148916238);
        let error = auth.complete_login("msa", "ref").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::ChildAccount);
        assert!(error.title().contains("Child account"));
        assert!(error.solution().contains("parent"));
        *mock.config.xsts_xerr.lock().unwrap() = Some(2148916233);
        let error = auth.complete_login("msa", "ref").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::NoXboxAccount);
        assert!(error.solution().contains("xbox.com"));
        *mock.config.xsts_xerr.lock().unwrap() = Some(2148916235);
        let error = auth.complete_login("msa", "ref").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::CountryUnavailable);
        *mock.config.xsts_xerr.lock().unwrap() = None;
        *mock.config.entitlements_empty.lock().unwrap() = true;
        let error = auth.complete_login("msa", "ref").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::GameNotOwned);
        assert!(error.solution().contains("owns Java Edition"));
        *mock.config.entitlements_empty.lock().unwrap() = false;
        *mock.config.profile_404.lock().unwrap() = true;
        let error = auth.complete_login("msa", "ref").await.unwrap_err();
        assert_eq!(error.kind, AuthErrorKind::NoMinecraftProfile);
    }

    #[test]
    fn offline_uuid_matches_standard_formula_and_custom_uuid_works() {
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
        assert_eq!(
            offline_uuid("Steve"),
            "5627dd98-e6be-3c21-b8a8-e92344183641"
        );
        let account = create_offline_account("Tester", None).unwrap();
        assert_eq!(account.user_type, "legacy");
        assert!(account.offline);
        let custom =
            create_offline_account("Tester", Some("12345678123456781234567812345678")).unwrap();
        assert_eq!(custom.uuid, "12345678-1234-5678-1234-567812345678");
        assert!(create_offline_account("Tester", Some("not-a-uuid")).is_err());
        assert!(create_offline_account("", None).is_err());
    }

    #[test]
    fn authlib_servers_require_https_and_microsoft_verification() {
        let mut store = AuthlibStore::default();
        assert!(
            store
                .add("Test", "https://auth.example.com", false, false)
                .is_err()
        );
        let server = store
            .add("Test", "https://auth.example.com/", false, true)
            .unwrap()
            .clone();
        assert_eq!(server.url, "https://auth.example.com");
        assert!(
            store
                .add("Dup", "https://auth.example.com", false, true)
                .is_err()
        );
        assert!(
            store
                .add("Http", "http://auth.example.com", false, true)
                .is_err()
        );
        assert!(
            store
                .add("HttpOk", "http://auth.example.com", true, true)
                .is_ok()
        );
        assert!(store.remove("https://auth.example.com"));
        assert_eq!(store.servers.len(), 1);
    }

    #[test]
    fn public_account_clone_removes_tokens() {
        let mut account = create_offline_account("Tester", None).unwrap();
        account.access_token = "secret".into();
        account.refresh_token = "refresh".into();
        let public = account.public_clone();
        assert!(public.access_token.is_empty());
        assert!(public.refresh_token.is_empty());
        assert_eq!(public.username, "Tester");
    }

    #[test]
    fn authlib_injector_arg_validates_jar_and_url() {
        let dir = std::env::temp_dir().join(format!("qelvo-authlib-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let jar = dir.join("authlib-injector.jar");
        std::fs::write(&jar, b"PK\x03\x04dummy").unwrap();
        let arg = authlib_injector_arg(&jar, "https://auth.example.com/api/yggdrasil").unwrap();
        assert!(arg.starts_with("-javaagent:"));
        assert!(arg.ends_with("=https://auth.example.com/api/yggdrasil"));
        assert!(authlib_injector_arg(&jar, "http://auth.example.com").is_err());
        let bad = dir.join("bad.jar");
        std::fs::write(&bad, b"not a zip").unwrap();
        assert!(authlib_injector_arg(&bad, "https://auth.example.com").is_err());
        assert!(
            authlib_injector_arg(&dir.join("missing.jar"), "https://auth.example.com").is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn authlib_authenticate_uses_yggdrasil_endpoint_and_parses_profile() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = socket.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(request.starts_with("POST /authserver/authenticate"));
            assert!(request.contains("hunter2-secret"));
            let body = r#"{"accessToken":"tok-123","selectedProfile":{"id":"12345678123456781234567812345678","name":"Alex"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(resp.as_bytes()).await.unwrap();
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let http_url = format!("http://127.0.0.1:{port}");
        // Insecure HTTP is only accepted when explicitly allowed.
        assert!(
            authlib_authenticate(&client, &http_url, "alex", "hunter2-secret", false)
                .await
                .is_err()
        );
        let account = authlib_authenticate(&client, &http_url, "alex", "hunter2-secret", true)
            .await
            .unwrap();
        assert_eq!(account.username, "Alex");
        assert_eq!(account.uuid, "12345678-1234-5678-1234-567812345678");
        assert_eq!(account.access_token, "tok-123");
        assert_eq!(account.authlib_server.as_deref(), Some(http_url.as_str()));
        assert!(!account.offline);
        handle.abort();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let _ = socket.read(&mut buf).await;
            let body = r#"{"error":"ForbiddenOperationException","errorMessage":"bad hunter2-secret or alex"}"#;
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(resp.as_bytes()).await.unwrap();
        });
        let err = authlib_authenticate(
            &client,
            &format!("http://127.0.0.1:{port}"),
            "alex",
            "hunter2-secret",
            true,
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("Incorrect username or password")
                || err.contains("incorrect username or password")
        );
        assert!(!err.contains("hunter2-secret"));
        assert!(!err.contains("alex"));
        handle.abort();
    }
}
