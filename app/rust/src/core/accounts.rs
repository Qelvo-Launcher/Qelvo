use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crust_core::authenticator::{
    Account, AccountMeta, AccountType, Authenticator, Yggdrasil,
};
use crust_core::network::HttpClient;
use uuid::Uuid;

use crate::api::types::{AccountSummary, DeviceCodeInfo};
use crate::core::model::StoredAccount;
use crate::core::Core;

pub fn add_offline(core: &Core, name: &str) -> Result<AccountSummary> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 16 {
        bail!("Offline username must be 1-16 characters");
    }
    let uuid = offline_uuid(name);
    {
        let mut accounts = core.accounts.write();
        if let Some(index) = accounts
            .accounts
            .iter()
            .position(|account| account.account.uuid == uuid)
        {
            accounts.accounts[index].account.name = name.to_owned();
            for (position, account) in accounts.accounts.iter_mut().enumerate() {
                account.active = position == index;
            }
        } else {
            for account in &mut accounts.accounts {
                account.active = false;
            }
            let account = Account {
                access_token: "offline".to_owned(),
                client_token: "qelvo".to_owned(),
                uuid: uuid.clone(),
                name: name.to_owned(),
                refresh_token: None,
                user_properties: "{}".to_owned(),
                meta: AccountMeta::offline(AccountType::Mojang, false),
                xbox_account: None,
                profile: Default::default(),
                client_id: None,
                user_info: None,
            };
            accounts.accounts.push(StoredAccount {
                kind: "offline".to_owned(),
                active: true,
                api_root: None,
                account,
            });
        }
        core.store.save_accounts(&accounts)?;
    }
    core.notify_accounts();
    core.toast("success", format!("Added offline account {name}"));
    Ok(AccountSummary {
        id: uuid.clone(),
        name: name.to_owned(),
        uuid,
        kind: "offline".to_owned(),
        skin_url: None,
        api_root: None,
        active: true,
    })
}

pub fn remove(core: &Core, id: &str) -> Result<()> {
    {
        let mut accounts = core.accounts.write();
        let before = accounts.accounts.len();
        accounts.accounts.retain(|account| account.account.uuid != id);
        if accounts.accounts.len() == before {
            bail!("Account not found");
        }
        if !accounts.accounts.iter().any(|account| account.active) {
            if let Some(first) = accounts.accounts.first_mut() {
                first.active = true;
            }
        }
        core.store.save_accounts(&accounts)?;
    }
    core.notify_accounts();
    core.toast("success", "Account removed");
    Ok(())
}

pub fn start_microsoft_login(core: Arc<Core>) -> Result<DeviceCodeInfo> {
    let (tx, rx) = mpsc::channel::<Result<DeviceCodeInfo>>();
    let core_for_task = Arc::clone(&core);
    core.runtime.spawn(async move {
        let result = async {
            let auth = Authenticator::new().context("Could not initialize Microsoft sign-in")?;
            let flow = auth
                .device_code()
                .await
                .context("Could not get the device code")?;
            let info = DeviceCodeInfo {
                flow_id: Uuid::new_v4().simple().to_string(),
                user_code: flow.user_code().to_owned(),
                verification_uri: flow.verification_uri().to_owned(),
                verification_uri_complete: flow.verification_uri_complete(),
                expires_in: flow.expires_in() as i64,
                message: flow.message().to_owned(),
            };
            let _ = tx.send(Ok(info));
            let account = flow.wait().await.context("Microsoft sign-in did not finish")?;
            Ok::<_, anyhow::Error>(account)
        }
        .await;
        match result {
            Ok(account) => {
                {
                    let mut accounts = core_for_task.accounts.write();
                    for stored in &mut accounts.accounts {
                        stored.active = false;
                    }
                    let uuid = account.uuid.clone();
                    if let Some(existing) = accounts
                        .accounts
                        .iter_mut()
                        .find(|stored| stored.account.uuid == uuid)
                    {
                        existing.account = account;
                        existing.kind = "microsoft".to_owned();
                        existing.active = true;
                        existing.api_root = None;
                    } else {
                        accounts.accounts.push(StoredAccount {
                            kind: "microsoft".to_owned(),
                            active: true,
                            api_root: None,
                            account,
                        });
                    }
                    let _ = core_for_task.store.save_accounts(&accounts);
                }
                core_for_task.notify_accounts();
                core_for_task.toast("success", "Microsoft account signed in");
            }
            Err(error) => {
                core_for_task.toast("error", format!("Microsoft sign-in failed: {error}"));
            }
        }
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(result) => result,
        Err(_) => bail!("Timed out while getting the Microsoft device code"),
    }
}

pub fn refresh(core: &Core, id: &str) -> Result<AccountSummary> {
    let stored = {
        let accounts = core.accounts.read();
        accounts
            .accounts
            .iter()
            .find(|account| account.account.uuid == id)
            .cloned()
            .context("Account not found")?
    };
    if stored.kind == "yggdrasil" {
        let Some(api_root) = stored.api_root.clone() else {
            return Ok(stored.summary());
        };
        let mut account = None;
        let mut last_error = None;
        for base in yggdrasil_auth_bases(&api_root) {
            let yggdrasil = Yggdrasil::with_api(HttpClient::new()?, base);
            match core.runtime.block_on(yggdrasil.refresh(&stored.account)) {
                Ok(value) => {
                    account = Some(value);
                    break;
                }
                Err(error) => {
                if last_error.is_none() {
                    last_error = Some(error);
                }
            }
            }
        }
        let account = match account {
            Some(account) => account,
            None => {
                return Err(anyhow::anyhow!(
                    "Failed to refresh external login token: {}",
                    last_error
                        .map(|error| error.to_string())
                        .unwrap_or_else(|| "unknown error".to_owned())
                ))
            }
        };
        {
            let mut accounts = core.accounts.write();
            if let Some(existing) = accounts
                .accounts
                .iter_mut()
                .find(|existing| existing.account.uuid == id)
            {
                existing.account = account;
            }
            core.store.save_accounts(&accounts)?;
        }
        core.notify_accounts();
        core.toast("success", "External login token refreshed");
        return Ok(core
            .accounts
            .read()
            .accounts
            .iter()
            .find(|account| account.account.uuid == id)
            .map(StoredAccount::summary)
            .unwrap_or_default());
    }
    if stored.kind != "microsoft" {
        return Ok(stored.summary());
    }
    let auth = Authenticator::new().context("Could not initialize Microsoft sign-in")?;
    let account = core
        .runtime
        .block_on(auth.refresh(&stored.account))
        .context("Failed to refresh Microsoft token")?;
    {
        let mut accounts = core.accounts.write();
        if let Some(existing) = accounts
            .accounts
            .iter_mut()
            .find(|existing| existing.account.uuid == id)
        {
            existing.account = account;
        }
        core.store.save_accounts(&accounts)?;
    }
    core.notify_accounts();
    Ok(core
        .accounts
        .read()
        .accounts
        .iter()
        .find(|account| account.account.uuid == id)
        .map(StoredAccount::summary)
        .unwrap_or_default())
}

fn yggdrasil_auth_bases(api_root: &str) -> Vec<String> {
    let root = api_root.trim().trim_end_matches('/');
    if root.ends_with("/authserver") {
        vec![root.to_owned()]
    } else {
        vec![format!("{root}/authserver"), root.to_owned()]
    }
}

fn ali_root(api_root: &str) -> String {
    let root = api_root.trim().trim_end_matches('/');
    root.strip_suffix("/authserver")
        .unwrap_or(root)
        .to_owned()
}

pub fn add_yggdrasil(
    core: &Core,
    api_root: &str,
    username: &str,
    password: &str,
) -> Result<AccountSummary> {
    let mut account = None;
    let mut last_error: Option<String> = None;
    for base in yggdrasil_auth_bases(api_root) {
        let yggdrasil = Yggdrasil::with_api(
            crust_core::network::HttpClient::new()?,
            base,
        );
        match core.runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(15),
                yggdrasil.login(username, Some(password)),
            )
            .await
        }) {
            Ok(Ok(value)) => {
                account = Some(value);
                break;
            }
            Ok(Err(error)) => {
                if last_error.is_none() {
                    last_error = Some(error.to_string());
                }
            }
            Err(_) => {
                if last_error.is_none() {
                    last_error = Some("request timed out after 15 seconds".to_owned());
                }
            }
        }
    }
    let account = match account {
        Some(account) => account,
        None => {
            return Err(anyhow::anyhow!(
                "External login failed: {}",
                last_error.unwrap_or_else(|| "unknown error".to_owned())
            ))
        }
    };
    let stored_root = ali_root(api_root);
    let uuid = account.uuid.clone();
    {
        let mut accounts = core.accounts.write();
        for stored in &mut accounts.accounts {
            stored.active = false;
        }
        accounts.accounts.push(StoredAccount {
            kind: "yggdrasil".to_owned(),
            active: true,
            api_root: Some(stored_root.clone()),
            account,
        });
        core.store.save_accounts(&accounts)?;
    }
    core.notify_accounts();
    core.toast("success", "External account signed in");
    Ok(AccountSummary {
        id: uuid.clone(),
        name: username.to_owned(),
        uuid,
        kind: "yggdrasil".to_owned(),
        skin_url: None,
        api_root: Some(stored_root.clone()),
        active: true,
    })
}

fn offline_uuid(name: &str) -> String {
    let uuid = Uuid::new_v3(
        &Uuid::NAMESPACE_OID,
        format!("OfflinePlayer:{name}").as_bytes(),
    );
    uuid.simple().to_string()
}
