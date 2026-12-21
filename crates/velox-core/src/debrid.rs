//! Debrid services: AllDebrid, Real-Debrid and Premiumize.
//!
//! Three operations are shared across providers:
//! - unlock a hoster link into a direct download link,
//! - upload a magnet for server-side downloading and poll its state,
//! - list the resulting files with direct links once ready.

use crate::error::{VeloxError, VeloxResult};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

const ALLDEBRID_API: &str = "https://api.alldebrid.com";
const REALDEBRID_API: &str = "https://api.real-debrid.com/rest/1.0";
const PREMIUMIZE_API: &str = "https://www.premiumize.me/api";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DebridProvider {
    #[default]
    AllDebrid,
    RealDebrid,
    Premiumize,
}

impl DebridProvider {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AllDebrid => "AllDebrid",
            Self::RealDebrid => "Real-Debrid",
            Self::Premiumize => "Premiumize",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInfo {
    pub username: String,
    #[serde(default)]
    pub is_premium: bool,
    #[serde(default)]
    pub premium_until: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockedLink {
    pub link: String,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagnetTicket {
    pub provider_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagnetState {
    pub downloaded: u64,
    pub total: u64,
    pub speed_bps: u64,
    pub seeders: u64,
    pub ready: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagnetFile {
    pub name: String,
    pub link: String,
}

fn provider_error(provider: DebridProvider, message: impl std::fmt::Display) -> VeloxError {
    VeloxError::invalid_state("debrid_error", format!("{} hatası: {}", provider.label(), message))
}

// ===========================================================================
// Public API (dispatches to the selected provider)
// ===========================================================================

pub async fn unlock_link(
    client: &reqwest::Client,
    provider: DebridProvider,
    api_key: &str,
    link: &str,
) -> VeloxResult<UnlockedLink> {
    match provider {
        DebridProvider::AllDebrid => ad_unlock(client, api_key, link).await,
        DebridProvider::RealDebrid => rd_unlock(client, api_key, link).await,
        DebridProvider::Premiumize => pm_unlock(client, api_key, link).await,
    }
}

pub async fn user_info(
    client: &reqwest::Client,
    provider: DebridProvider,
    api_key: &str,
) -> VeloxResult<UserInfo> {
    match provider {
        DebridProvider::AllDebrid => ad_user(client, api_key).await,
        DebridProvider::RealDebrid => rd_user(client, api_key).await,
        DebridProvider::Premiumize => pm_user(client, api_key).await,
    }
}

pub async fn upload_magnet(
    client: &reqwest::Client,
    provider: DebridProvider,
    api_key: &str,
    magnet: &str,
) -> VeloxResult<MagnetTicket> {
    match provider {
        DebridProvider::AllDebrid => ad_upload(client, api_key, magnet).await,
        DebridProvider::RealDebrid => rd_add_magnet(client, api_key, magnet).await,
        DebridProvider::Premiumize => pm_create_transfer(client, api_key, magnet).await,
    }
}

pub async fn magnet_status(
    client: &reqwest::Client,
    provider: DebridProvider,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<MagnetState> {
    match provider {
        DebridProvider::AllDebrid => ad_status(client, api_key, ticket_id).await,
        DebridProvider::RealDebrid => rd_status(client, api_key, ticket_id).await,
        DebridProvider::Premiumize => pm_status(client, api_key, ticket_id).await,
    }
}

/// `magnet` is needed by providers whose file list is derived from the
/// original magnet (Premiumize) instead of the ticket id.
pub async fn magnet_files(
    client: &reqwest::Client,
    provider: DebridProvider,
    api_key: &str,
    ticket_id: &str,
    magnet: &str,
) -> VeloxResult<Vec<MagnetFile>> {
    match provider {
        DebridProvider::AllDebrid => ad_files(client, api_key, ticket_id).await,
        DebridProvider::RealDebrid => rd_files(client, api_key, ticket_id).await,
        DebridProvider::Premiumize => pm_files(client, api_key, magnet).await,
    }
}

// ===========================================================================
// AllDebrid
// ===========================================================================

#[derive(Debug, Deserialize)]
struct AdEnvelope<T> {
    status: String,
    data: Option<T>,
    error: Option<AdApiError>,
}

#[derive(Debug, Deserialize)]
struct AdApiError {
    code: Option<String>,
    message: Option<String>,
}

fn ad_error_message(error: Option<AdApiError>) -> String {
    match error {
        Some(AdApiError {
            code: Some(code),
            message: Some(message),
        }) => format!("{} ({})", message, code),
        Some(AdApiError {
            code: None,
            message: Some(message),
        }) => message,
        Some(AdApiError { code, message: None }) => {
            code.unwrap_or_else(|| "bilinmeyen hata".into())
        }
        None => "bilinmeyen hata".into(),
    }
}

fn ad_parse<T: DeserializeOwned>(body: &str) -> VeloxResult<T> {
    let envelope: AdEnvelope<T> = serde_json::from_str(body)
        .map_err(|e| provider_error(DebridProvider::AllDebrid, format!("yanıt çözülemedi: {e}")))?;
    if envelope.status == "success" {
        envelope.data.ok_or_else(|| {
            provider_error(DebridProvider::AllDebrid, "yanıt boş")
        })
    } else {
        Err(provider_error(
            DebridProvider::AllDebrid,
            ad_error_message(envelope.error),
        ))
    }
}

#[derive(Debug, Deserialize)]
struct AdUnlockData {
    link: String,
    #[serde(default)]
    filename: Option<String>,
}

async fn ad_unlock(
    client: &reqwest::Client,
    api_key: &str,
    link: &str,
) -> VeloxResult<UnlockedLink> {
    let body = client
        .post(format!("{}/v4/link/unlock", ALLDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("link", link)])
        .send()
        .await?
        .text()
        .await?;
    let data: AdUnlockData = ad_parse(&body)?;
    Ok(UnlockedLink {
        link: data.link,
        filename: data.filename,
    })
}

#[derive(Debug, Deserialize)]
struct AdUserData {
    user: AdUser,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdUser {
    username: String,
    #[serde(default)]
    is_premium: bool,
    #[serde(default)]
    premium_until: Option<i64>,
}

async fn ad_user(client: &reqwest::Client, api_key: &str) -> VeloxResult<UserInfo> {
    let body = client
        .get(format!("{}/v4/user", ALLDEBRID_API))
        .bearer_auth(api_key)
        .send()
        .await?
        .text()
        .await?;
    let data: AdUserData = ad_parse(&body)?;
    Ok(UserInfo {
        username: data.user.username,
        is_premium: data.user.is_premium,
        premium_until: data.user.premium_until,
    })
}

#[derive(Debug, Deserialize)]
struct AdUploadData {
    #[serde(default)]
    magnets: Vec<AdUploadedMagnet>,
}

#[derive(Debug, Deserialize)]
struct AdUploadedMagnet {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    error: Option<AdApiError>,
}

async fn ad_upload(
    client: &reqwest::Client,
    api_key: &str,
    magnet: &str,
) -> VeloxResult<MagnetTicket> {
    let body = client
        .post(format!("{}/v4/magnet/upload", ALLDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("magnets[]", magnet)])
        .send()
        .await?
        .text()
        .await?;
    let data: AdUploadData = ad_parse(&body)?;
    let first = data.magnets.into_iter().next().ok_or_else(|| {
        provider_error(DebridProvider::AllDebrid, "magnet yanıtı boş")
    })?;
    if let Some(err) = first.error {
        return Err(provider_error(
            DebridProvider::AllDebrid,
            ad_error_message(Some(err)),
        ));
    }
    let id = first
        .id
        .ok_or_else(|| provider_error(DebridProvider::AllDebrid, "magnet id döndürmedi"))?;
    Ok(MagnetTicket {
        provider_id: id.to_string(),
        name: first.name.unwrap_or_else(|| "Magnet".to_string()),
    })
}

#[derive(Debug, Deserialize)]
struct AdStatusData {
    #[serde(default)]
    magnets: Vec<AdMagnetStatus>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdMagnetStatus {
    #[serde(default)]
    size: u64,
    #[serde(default)]
    status_code: u32,
    #[serde(default)]
    status: String,
    #[serde(default)]
    downloaded: u64,
    #[serde(default)]
    download_speed: u64,
    #[serde(default)]
    seeders: u64,
}

fn ad_state(status: &AdMagnetStatus) -> MagnetState {
    MagnetState {
        downloaded: status.downloaded,
        total: status.size,
        speed_bps: status.download_speed,
        seeders: status.seeders,
        ready: status.status_code == 4,
        error: if status.status_code >= 5 {
            Some(format!("{} (kod {})", status.status, status.status_code))
        } else {
            None
        },
    }
}

async fn ad_status(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<MagnetState> {
    let body = client
        .post(format!("{}/v4.1/magnet/status", ALLDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("id", ticket_id)])
        .send()
        .await?
        .text()
        .await?;
    let data: AdStatusData = ad_parse(&body)?;
    let status = data
        .magnets
        .into_iter()
        .next()
        .ok_or_else(|| provider_error(DebridProvider::AllDebrid, "magnet durumu boş"))?;
    Ok(ad_state(&status))
}

#[derive(Debug, Deserialize)]
struct AdFilesData {
    #[serde(default)]
    magnets: Vec<AdFilesMagnet>,
}

#[derive(Debug, Deserialize)]
struct AdFilesMagnet {
    #[serde(default)]
    files: Vec<AdFileNode>,
}

#[derive(Debug, Deserialize)]
struct AdFileNode {
    n: String,
    #[serde(default)]
    l: Option<String>,
    #[serde(default)]
    e: Option<Vec<AdFileNode>>,
}

fn ad_flatten(nodes: &[AdFileNode], prefix: &str, out: &mut Vec<MagnetFile>) {
    for node in nodes {
        let path = if prefix.is_empty() {
            node.n.clone()
        } else {
            format!("{}/{}", prefix, node.n)
        };
        if let Some(link) = &node.l {
            out.push(MagnetFile {
                name: path.clone(),
                link: link.clone(),
            });
        }
        if let Some(children) = &node.e {
            ad_flatten(children, &path, out);
        }
    }
}

async fn ad_files(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<Vec<MagnetFile>> {
    let body = client
        .post(format!("{}/v4/magnet/files", ALLDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("id[]", ticket_id)])
        .send()
        .await?
        .text()
        .await?;
    let data: AdFilesData = ad_parse(&body)?;
    let mut out = Vec::new();
    for magnet in data.magnets {
        ad_flatten(&magnet.files, "", &mut out);
    }
    Ok(out)
}

// ===========================================================================
// Real-Debrid
// ===========================================================================

#[derive(Debug, Deserialize)]
struct RdError {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_code: Option<i64>,
}

fn rd_parse<T: DeserializeOwned>(status: reqwest::StatusCode, body: &str) -> VeloxResult<T> {
    if !status.is_success() {
        let detail = serde_json::from_str::<RdError>(body)
            .ok()
            .and_then(|e| {
                e.error.map(|msg| match e.error_code {
                    Some(code) => format!("{} (kod {})", msg, code),
                    None => msg,
                })
            })
            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        return Err(provider_error(DebridProvider::RealDebrid, detail));
    }
    serde_json::from_str(body).map_err(|e| {
        provider_error(
            DebridProvider::RealDebrid,
            format!("yanıt çözülemedi: {}", e),
        )
    })
}

#[derive(Debug, Deserialize)]
struct RdUser {
    #[serde(default)]
    username: String,
    #[serde(default)]
    premium: i64,
    #[serde(default)]
    r#type: String,
}

async fn rd_user(client: &reqwest::Client, api_key: &str) -> VeloxResult<UserInfo> {
    let resp = client
        .get(format!("{}/user", REALDEBRID_API))
        .bearer_auth(api_key)
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    let user: RdUser = rd_parse(status, &body)?;
    Ok(UserInfo {
        username: if user.username.is_empty() {
            "Real-Debrid".to_string()
        } else {
            user.username
        },
        is_premium: user.premium > 0 || user.r#type == "premium",
        premium_until: if user.premium > 0 { Some(user.premium) } else { None },
    })
}

#[derive(Debug, Deserialize)]
struct RdUnrestricted {
    #[serde(default)]
    download: String,
    #[serde(default)]
    filename: Option<String>,
}

async fn rd_unlock(
    client: &reqwest::Client,
    api_key: &str,
    link: &str,
) -> VeloxResult<UnlockedLink> {
    let resp = client
        .post(format!("{}/unrestrict/link", REALDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("link", link)])
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    let data: RdUnrestricted = rd_parse(status, &body)?;
    Ok(UnlockedLink {
        link: data.download,
        filename: data.filename,
    })
}

#[derive(Debug, Deserialize)]
struct RdAddedTorrent {
    #[serde(default)]
    id: String,
}

async fn rd_add_magnet(
    client: &reqwest::Client,
    api_key: &str,
    magnet: &str,
) -> VeloxResult<MagnetTicket> {
    let resp = client
        .post(format!("{}/torrents/addMagnet", REALDEBRID_API))
        .bearer_auth(api_key)
        .form(&[("magnet", magnet)])
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    let added: RdAddedTorrent = rd_parse(status, &body)?;
    if added.id.is_empty() {
        return Err(provider_error(
            DebridProvider::RealDebrid,
            "torrent id döndürmedi",
        ));
    }
    Ok(MagnetTicket {
        provider_id: added.id,
        name: "Magnet".to_string(),
    })
}

#[derive(Debug, Deserialize, Default)]
struct RdTorrentInfo {
    #[serde(default)]
    status: String,
    #[serde(default)]
    progress: u32,
    #[serde(default)]
    speed: Option<u64>,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    links: Vec<String>,
    #[serde(default)]
    seeders: Option<u32>,
}

fn rd_state(info: &RdTorrentInfo) -> MagnetState {
    let ready = info.status == "downloaded";
    let error = match info.status.as_str() {
        "magnet_error" | "error" | "virus" | "dead" => {
            Some(format!("durum: {}", info.status))
        }
        _ => None,
    };
    MagnetState {
        downloaded: info.bytes * info.progress as u64 / 100,
        total: info.bytes,
        speed_bps: info.speed.unwrap_or(0),
        seeders: info.seeders.unwrap_or(0) as u64,
        ready,
        error,
    }
}

async fn rd_torrent_info(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<RdTorrentInfo> {
    let resp = client
        .get(format!("{}/torrents/info/{}", REALDEBRID_API, ticket_id))
        .bearer_auth(api_key)
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    rd_parse(status, &body)
}

async fn rd_status(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<MagnetState> {
    let info = rd_torrent_info(client, api_key, ticket_id).await?;
    // Files must be selected before the torrent starts.
    if info.status == "waiting_files_selection" {
        let _ = client
            .post(format!("{}/torrents/selectFiles/{}", REALDEBRID_API, ticket_id))
            .bearer_auth(api_key)
            .form(&[("files", "all")])
            .send()
            .await;
    }
    Ok(rd_state(&info))
}

async fn rd_files(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<Vec<MagnetFile>> {
    let info = rd_torrent_info(client, api_key, ticket_id).await?;
    let mut files = Vec::new();
    for link in info.links {
        match rd_unlock(client, api_key, &link).await {
            Ok(unlocked) => files.push(MagnetFile {
                name: unlocked
                    .filename
                    .unwrap_or_else(|| format!("file-{}", files.len() + 1)),
                link: unlocked.link,
            }),
            Err(_) => continue,
        }
    }
    Ok(files)
}

// ===========================================================================
// Premiumize
// ===========================================================================

#[derive(Debug, Deserialize)]
struct PmEnvelope {
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Option<String>,
}

fn pm_check(status: &str, message: Option<&str>) -> VeloxResult<()> {
    if status == "success" {
        Ok(())
    } else {
        Err(provider_error(
            DebridProvider::Premiumize,
            message.unwrap_or("bilinmeyen hata"),
        ))
    }
}

fn pm_parse<T: DeserializeOwned>(body: &str) -> VeloxResult<T> {
    let envelope: PmEnvelope = serde_json::from_str(body).map_err(|e| {
        provider_error(DebridProvider::Premiumize, format!("yanıt çözülemedi: {e}"))
    })?;
    pm_check(&envelope.status, envelope.message.as_deref())?;
    serde_json::from_str(body).map_err(|e| {
        provider_error(DebridProvider::Premiumize, format!("yanıt çözülemedi: {e}"))
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PmAccount {
    #[serde(default)]
    status: String,
    #[serde(default)]
    customer_id: Option<u64>,
    #[serde(default)]
    premium_until: Option<i64>,
    #[serde(default)]
    message: Option<String>,
}

async fn pm_user(client: &reqwest::Client, api_key: &str) -> VeloxResult<UserInfo> {
    let body = client
        .get(format!("{}/account/info", PREMIUMIZE_API))
        .query(&[("apikey", api_key)])
        .send()
        .await?
        .text()
        .await?;
    let account: PmAccount = serde_json::from_str(&body).map_err(|e| {
        provider_error(DebridProvider::Premiumize, format!("yanıt çözülemedi: {e}"))
    })?;
    pm_check(&account.status, account.message.as_deref())?;
    let premium_until = account.premium_until;
    Ok(UserInfo {
        username: account
            .customer_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "Premiumize".to_string()),
        is_premium: premium_until.map(|until| until > 0).unwrap_or(false),
        premium_until,
    })
}

#[derive(Debug, Deserialize)]
struct PmContent {
    #[serde(default)]
    path: String,
    #[serde(default)]
    link: String,
}

#[derive(Debug, Deserialize)]
struct PmDirect {
    #[serde(default)]
    content: Vec<PmContent>,
}

async fn pm_directdl(
    client: &reqwest::Client,
    api_key: &str,
    src: &str,
) -> VeloxResult<PmDirect> {
    let body = client
        .post(format!("{}/transfer/directdl", PREMIUMIZE_API))
        .form(&[("apikey", api_key), ("src", src)])
        .send()
        .await?
        .text()
        .await?;
    pm_parse(&body)
}

async fn pm_unlock(
    client: &reqwest::Client,
    api_key: &str,
    link: &str,
) -> VeloxResult<UnlockedLink> {
    let direct = pm_directdl(client, api_key, link).await?;
    let first = direct
        .content
        .into_iter()
        .find(|c| !c.link.is_empty())
        .ok_or_else(|| provider_error(DebridProvider::Premiumize, "içerik döndürmedi"))?;
    Ok(UnlockedLink {
        link: first.link,
        filename: first.path.rsplit('/').next().map(|s| s.to_string()),
    })
}

#[derive(Debug, Deserialize)]
struct PmCreatedTransfer {
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

async fn pm_create_transfer(
    client: &reqwest::Client,
    api_key: &str,
    magnet: &str,
) -> VeloxResult<MagnetTicket> {
    let body = client
        .post(format!("{}/transfer/create", PREMIUMIZE_API))
        .form(&[("apikey", api_key), ("src", magnet)])
        .send()
        .await?
        .text()
        .await?;
    let created: PmCreatedTransfer = serde_json::from_str(&body).map_err(|e| {
        provider_error(DebridProvider::Premiumize, format!("yanıt çözülemedi: {e}"))
    })?;
    pm_check(&created.status, created.message.as_deref())?;
    let id = created
        .id
        .ok_or_else(|| provider_error(DebridProvider::Premiumize, "transfer id döndürmedi"))?;
    Ok(MagnetTicket {
        provider_id: id,
        name: created.name.unwrap_or_else(|| "Magnet".to_string()),
    })
}

#[derive(Debug, Deserialize)]
struct PmTransfer {
    #[serde(default)]
    id: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    progress: f64,
    #[serde(default)]
    speed: Option<u64>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PmTransferList {
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    transfers: Vec<PmTransfer>,
}

fn pm_state(transfer: &PmTransfer) -> MagnetState {
    let ready = transfer.status == "finished" || transfer.status == "seeding";
    let error = if transfer.status == "error" {
        Some(
            transfer
                .message
                .clone()
                .unwrap_or_else(|| "transfer hatası".to_string()),
        )
    } else {
        None
    };
    let total = transfer.size.unwrap_or(0);
    MagnetState {
        downloaded: (transfer.progress * total as f64) as u64,
        total,
        speed_bps: transfer.speed.unwrap_or(0),
        seeders: 0,
        ready,
        error,
    }
}

async fn pm_status(
    client: &reqwest::Client,
    api_key: &str,
    ticket_id: &str,
) -> VeloxResult<MagnetState> {
    let body = client
        .get(format!("{}/transfer/list", PREMIUMIZE_API))
        .query(&[("apikey", api_key)])
        .send()
        .await?
        .text()
        .await?;
    let list: PmTransferList = serde_json::from_str(&body).map_err(|e| {
        provider_error(DebridProvider::Premiumize, format!("yanıt çözülemedi: {e}"))
    })?;
    pm_check(&list.status, list.message.as_deref())?;
    let transfer = list
        .transfers
        .into_iter()
        .find(|t| t.id == ticket_id)
        .ok_or_else(|| provider_error(DebridProvider::Premiumize, "transfer bulunamadı"))?;
    Ok(pm_state(&transfer))
}

async fn pm_files(
    client: &reqwest::Client,
    api_key: &str,
    magnet: &str,
) -> VeloxResult<Vec<MagnetFile>> {
    let direct = pm_directdl(client, api_key, magnet).await?;
    Ok(direct
        .content
        .into_iter()
        .filter(|c| !c.link.is_empty())
        .map(|c| MagnetFile {
            name: c.path,
            link: c.link,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alldebrid_envelope_success_and_error() {
        let body = r#"{"status":"success","data":{"link":"https://direct/x.mkv","filename":"x.mkv"}}"#;
        let data: AdUnlockData = ad_parse(body).unwrap();
        assert_eq!(data.link, "https://direct/x.mkv");

        let err = ad_parse::<AdUnlockData>(
            r#"{"status":"error","error":{"code":"LINK_HOST_NOT_SUPPORTED","message":"not supported"}}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("LINK_HOST_NOT_SUPPORTED"));
    }

    #[test]
    fn alldebrid_status_maps_codes() {
        let pending: AdMagnetStatus = serde_json::from_str(
            r#"{"size":1000,"statusCode":1,"status":"Downloading","downloaded":250,"downloadSpeed":42,"seeders":3}"#,
        )
        .unwrap();
        let state = ad_state(&pending);
        assert!(!state.ready);
        assert_eq!(state.downloaded, 250);
        assert_eq!(state.speed_bps, 42);

        let ready: AdMagnetStatus =
            serde_json::from_str(r#"{"statusCode":4,"status":"Ready"}"#).unwrap();
        assert!(ad_state(&ready).ready);

        let failed: AdMagnetStatus =
            serde_json::from_str(r#"{"statusCode":6,"status":"Error"}"#).unwrap();
        assert!(ad_state(&failed).error.is_some());
    }

    #[test]
    fn alldebrid_files_flatten_nested_tree() {
        let nodes: Vec<AdFileNode> = serde_json::from_str(
            r#"[
                {"n":"Sub","e":[{"n":"a.txt","l":"https://f/a"},{"n":"Deep","e":[{"n":"b.txt","l":"https://f/b"}]}]},
                {"n":"root.txt","l":"https://f/c"}
            ]"#,
        )
        .unwrap();
        let mut out = Vec::new();
        ad_flatten(&nodes, "", &mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].name, "Sub/a.txt");
        assert_eq!(out[1].name, "Sub/Deep/b.txt");
        assert_eq!(out[2].link, "https://f/c");
    }

    #[test]
    fn realdebrid_state_from_torrent_info() {
        let info: RdTorrentInfo = serde_json::from_str(
            r#"{"status":"downloading","progress":50,"speed":1024,"bytes":1000,"seeders":5}"#,
        )
        .unwrap();
        let state = rd_state(&info);
        assert!(!state.ready);
        assert_eq!(state.downloaded, 500);
        assert_eq!(state.speed_bps, 1024);

        let ready: RdTorrentInfo =
            serde_json::from_str(r#"{"status":"downloaded","progress":100,"bytes":1000}"#)
                .unwrap();
        assert!(rd_state(&ready).ready);

        let dead: RdTorrentInfo =
            serde_json::from_str(r#"{"status":"dead","progress":0}"#).unwrap();
        assert!(rd_state(&dead).error.is_some());
    }

    #[test]
    fn realdebrid_error_body_is_reported() {
        let err = rd_parse::<RdUnrestricted>(
            reqwest::StatusCode::UNAUTHORIZED,
            r#"{"error":"bad_token","error_code":8}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("bad_token"));
        assert!(err.contains("8"));
    }

    #[test]
    fn premiumize_transfer_state() {
        let running: PmTransfer = serde_json::from_str(
            r#"{"id":"abc","name":"x","status":"running","progress":0.5,"size":1000,"speed":64}"#,
        )
        .unwrap();
        let state = pm_state(&running);
        assert!(!state.ready);
        assert_eq!(state.downloaded, 500);

        let finished: PmTransfer =
            serde_json::from_str(r#"{"id":"abc","status":"finished","progress":1.0,"size":1000}"#)
                .unwrap();
        assert!(pm_state(&finished).ready);

        let failed: PmTransfer =
            serde_json::from_str(r#"{"id":"abc","status":"error","message":"boom"}"#).unwrap();
        assert_eq!(pm_state(&failed).error.as_deref(), Some("boom"));
    }

    #[test]
    fn premiumize_directdl_parsing() {
        let body = r#"{
            "status": "success",
            "content": [
                {"path": "folder/movie.mkv", "size": 10, "link": "https://pm/dl/movie.mkv"}
            ]
        }"#;
        let direct: PmDirect = pm_parse(body).unwrap();
        assert_eq!(direct.content[0].path, "folder/movie.mkv");
    }

    #[test]
    fn provider_labels() {
        assert_eq!(DebridProvider::AllDebrid.label(), "AllDebrid");
        assert_eq!(DebridProvider::RealDebrid.label(), "Real-Debrid");
        assert_eq!(DebridProvider::Premiumize.label(), "Premiumize");
    }
}