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
        bail!("离线用户名需要 1-16 个字符");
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
        core.save_accounts_file()?;
    }
    core.notify_accounts();
    core.toast("success", format!("已添加离线账户 {name}"));
    Ok(AccountSummary {
        id: uuid.clone(),
        name: name.to_owned(),
        uuid,
        kind: "offline".to_owned(),
        skin_url: None,
        active: true,
    })
}

pub fn remove(core: &Core, id: &str) -> Result<()> {
    {
        let mut accounts = core.accounts.write();
        let before = accounts.accounts.len();
        accounts.accounts.retain(|account| account.account.uuid != id);
        if accounts.accounts.len() == before {
            bail!("账户不存在");
        }
        if !accounts.accounts.iter().any(|account| account.active) {
            if let Some(first) = accounts.accounts.first_mut() {
                first.active = true;
            }
        }
        core.save_accounts_file()?;
    }
    core.notify_accounts();
    core.toast("success", "账户已移除");
    Ok(())
}

pub fn start_microsoft_login(core: Arc<Core>) -> Result<DeviceCodeInfo> {
    let (tx, rx) = mpsc::channel::<Result<DeviceCodeInfo>>();
    let core_for_task = Arc::clone(&core);
    core.runtime.spawn(async move {
        let result = async {
            let auth = Authenticator::new().context("无法初始化微软登录")?;
            let flow = auth
                .device_code()
                .await
                .context("无法获取设备代码")?;
            let info = DeviceCodeInfo {
                flow_id: Uuid::new_v4().simple().to_string(),
                user_code: flow.user_code().to_owned(),
                verification_uri: flow.verification_uri().to_owned(),
                verification_uri_complete: flow.verification_uri_complete(),
                expires_in: flow.expires_in() as i64,
                message: flow.message().to_owned(),
            };
            let _ = tx.send(Ok(info));
            let account = flow.wait().await.context("微软登录未完成")?;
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
                    let _ = core_for_task.save_accounts_file();
                }
                core_for_task.notify_accounts();
                core_for_task.toast("success", "微软账户登录成功");
            }
            Err(error) => {
                core_for_task.toast("error", format!("微软登录失败：{error}"));
            }
        }
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(result) => result,
        Err(_) => bail!("获取微软设备代码超时"),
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
            .context("账户不存在")?
    };
    if stored.kind == "yggdrasil" {
        let Some(api_root) = stored.api_root.clone() else {
            return Ok(stored.summary());
        };
        let yggdrasil = Yggdrasil::with_api(HttpClient::new()?, api_root);
        let account = core
            .runtime
            .block_on(yggdrasil.refresh(&stored.account))
            .context("刷新外置登录令牌失败")?;
        {
            let mut accounts = core.accounts.write();
            if let Some(existing) = accounts
                .accounts
                .iter_mut()
                .find(|existing| existing.account.uuid == id)
            {
                existing.account = account;
            }
            core.save_accounts_file()?;
        }
        core.notify_accounts();
        core.toast("success", "外置登录令牌已刷新");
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
    let auth = Authenticator::new().context("无法初始化微软登录")?;
    let account = core
        .runtime
        .block_on(auth.refresh(&stored.account))
        .context("刷新微软令牌失败")?;
    {
        let mut accounts = core.accounts.write();
        if let Some(existing) = accounts
            .accounts
            .iter_mut()
            .find(|existing| existing.account.uuid == id)
        {
            existing.account = account;
        }
        core.save_accounts_file()?;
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

pub fn add_yggdrasil(
    core: &Core,
    api_root: &str,
    username: &str,
    password: &str,
) -> Result<AccountSummary> {
    let yggdrasil = Yggdrasil::with_api(
        crust_core::network::HttpClient::new()?,
        api_root.trim_end_matches('/'),
    );
    let account = core
        .runtime
        .block_on(yggdrasil.login(username, Some(password)))
        .context("外置登录失败")?;
    let uuid = account.uuid.clone();
    {
        let mut accounts = core.accounts.write();
        for stored in &mut accounts.accounts {
            stored.active = false;
        }
        accounts.accounts.push(StoredAccount {
            kind: "yggdrasil".to_owned(),
            active: true,
            api_root: Some(api_root.trim_end_matches('/').to_owned()),
            account,
        });
        core.save_accounts_file()?;
    }
    core.notify_accounts();
    core.toast("success", "外置账户登录成功");
    Ok(AccountSummary {
        id: uuid.clone(),
        name: username.to_owned(),
        uuid,
        kind: "yggdrasil".to_owned(),
        skin_url: None,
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
