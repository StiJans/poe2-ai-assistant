use super::{open_external_url, BuildContext, EquippedSlotSummary};
use crate::storage::{load_ggg_tokens, save_ggg_tokens};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const GGG_AUTHORIZE_URL: &str = "https://www.pathofexile.com/oauth/authorize";
const GGG_TOKEN_URL: &str = "https://www.pathofexile.com/oauth/token";
const GGG_API_BASE: &str = "https://api.pathofexile.com";
const USER_AGENT: &str = "OAuth poe2-ai-assistant/0.2.0 (contact: github.com/poe2-ai-assistant)";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GggTokenBundle {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GggCharacterSummary {
    pub name: String,
    pub class: String,
    pub league: String,
    pub level: u32,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default = "default_expires")]
    expires_in: i64,
}

fn default_expires() -> i64 {
    36000 // 10 hours for GGG public desktop clients
}

#[derive(Debug, Deserialize)]
struct CharactersListResponse {
    #[serde(default)]
    characters: Vec<GggCharacterRaw>,
}

#[derive(Debug, Deserialize)]
struct SingleCharacterResponse {
    character: GggCharacterRaw,
}

#[derive(Debug, Deserialize)]
struct GggCharacterRaw {
    name: String,
    #[serde(default)]
    class: String,
    #[serde(default)]
    league: String,
    #[serde(default)]
    level: u32,
    #[serde(default)]
    equipment: Vec<GggItemRaw>,
    #[serde(default)]
    passives: Option<GggPassivesRaw>,
}

#[derive(Debug, Deserialize)]
struct GggPassivesRaw {
    #[serde(default)]
    hashes: Vec<u32>,
}

#[derive(Debug, Deserialize)]
struct GggItemRaw {
    #[serde(default)]
    name: String,
    #[serde(rename = "typeLine", default)]
    type_line: String,
    #[serde(rename = "inventoryId", default)]
    inventory_id: String,
}

/// Runs the official GGG OAuth 2.1 Authorization Code + PKCE flow via an ephemeral localhost callback.
pub async fn authorize_with_pkce(client_id: &str) -> Result<Vec<GggCharacterSummary>, String> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err(
            "Enter your GGG OAuth Client ID first (registered at pathofexile.com/developer/docs)"
                .to_string(),
        );
    }

    // One-shot loopback listener; closes immediately after receiving the OAuth callback.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind local OAuth callback port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Local addr error: {e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let verifier = generate_pkce_verifier();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state_token = generate_pkce_verifier()[..20].to_string();

    let auth_url = format!(
        "{GGG_AUTHORIZE_URL}?client_id={cid}&response_type=code&scope=account:profile%20account:characters&state={state_token}&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256",
        url_encode(&redirect_uri)
    );

    open_external_url(&auth_url)?;

    // Wait up to 120 seconds for browser redirect
    let (code, returned_state) = tokio::time::timeout(
        Duration::from_secs(120),
        wait_for_oauth_callback(listener),
    )
    .await
    .map_err(|_| "GGG OAuth timed out (120s)".to_string())??;

    if returned_state != state_token {
        return Err("OAuth state mismatch — aborted for security".to_string());
    }

    let client = build_http_client()?;
    let resp = client
        .post(GGG_TOKEN_URL)
        .form(&[
            ("client_id", cid),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", "account:profile account:characters"),
        ])
        .send()
        .await
        .map_err(|e| format!("Token exchange failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("GGG token error HTTP {status}: {body}"));
    }

    let tok: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid token JSON: {e}"))?;

    let bundle = GggTokenBundle {
        access_token: tok.access_token,
        refresh_token: tok.refresh_token,
        expires_at: Utc::now().timestamp() + tok.expires_in - 60,
    };
    save_ggg_tokens(&serde_json::to_string(&bundle).map_err(|e| e.to_string())?)?;

    list_characters(cid).await
}

pub async fn list_characters(client_id: &str) -> Result<Vec<GggCharacterSummary>, String> {
    let token = ensure_valid_access_token(client_id).await?;
    let client = build_http_client()?;

    let resp = client
        .get(format!("{GGG_API_BASE}/character/poe2"))
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| format!("Failed to list PoE 2 characters: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GGG /character/poe2 returned HTTP {} (re-authorize if expired)",
            resp.status()
        ));
    }

    let parsed: CharactersListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid characters JSON: {e}"))?;

    Ok(parsed
        .characters
        .into_iter()
        .map(|c| GggCharacterSummary {
            name: c.name,
            class: c.class,
            league: c.league,
            level: c.level,
        })
        .collect())
}

pub async fn fetch_character_build(
    client_id: &str,
    character_name: &str,
) -> Result<BuildContext, String> {
    let char_name = character_name.trim();
    if char_name.is_empty() {
        return Err("Select a character name first".to_string());
    }

    let token = ensure_valid_access_token(client_id).await?;
    let client = build_http_client()?;
    let url = format!("{GGG_API_BASE}/character/poe2/{}", url_encode(char_name));

    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch character '{char_name}': {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GGG character endpoint returned HTTP {}",
            resp.status()
        ));
    }

    let payload: SingleCharacterResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid character JSON: {e}"))?;

    let c = payload.character;
    let mut equipped = HashMap::new();
    for item in c.equipment {
        let slot = if item.inventory_id.is_empty() {
            "Gear".to_string()
        } else {
            item.inventory_id
        };
        let display_name = if item.name.is_empty() {
            item.type_line.clone()
        } else {
            item.name
        };
        equipped.insert(
            slot.clone(),
            EquippedSlotSummary {
                slot,
                name: display_name,
                base_type: item.type_line,
                weapon_dps: None,
                spirit: None,
            },
        );
    }

    let passive_node_ids = c.passives.map(|p| p.hashes).unwrap_or_default();

    Ok(BuildContext {
        name: format!("{} ({})", c.name, c.class),
        class_name: c.class.clone(),
        ascendancy: c.class,
        level: c.level,
        source: "ggg_oauth".to_string(),
        main_skill: String::new(),
        dps: None,
        ehp: None,
        life: None,
        energy_shield: None,
        spirit: None,
        fire_res: 0,
        cold_res: 0,
        lightning_res: 0,
        chaos_res: 0,
        strength: 0,
        dexterity: 0,
        intelligence: 0,
        passive_node_ids,
        equipped,
        notes: format!("League: {}", c.league),
        imported_at: Utc::now().timestamp(),
    })
}

async fn ensure_valid_access_token(client_id: &str) -> Result<String, String> {
    let raw = load_ggg_tokens().ok_or_else(|| "Not connected to GGG OAuth yet".to_string())?;
    let bundle: GggTokenBundle =
        serde_json::from_str(&raw).map_err(|_| "Corrupted GGG token in Keychain".to_string())?;

    if Utc::now().timestamp() < bundle.expires_at {
        return Ok(bundle.access_token);
    }

    let Some(refresh) = bundle.refresh_token else {
        return Err("GGG OAuth access token expired — please reconnect".to_string());
    };

    let client = build_http_client()?;
    let resp = client
        .post(GGG_TOKEN_URL)
        .form(&[
            ("client_id", client_id.trim()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("GGG token refresh failed: {e}"))?;

    if !resp.status().is_success() {
        return Err("GGG refresh token expired — please reconnect".to_string());
    }

    let tok: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid refresh JSON: {e}"))?;

    let updated = GggTokenBundle {
        access_token: tok.access_token.clone(),
        refresh_token: tok.refresh_token.or(Some(refresh)),
        expires_at: Utc::now().timestamp() + tok.expires_in - 60,
    };
    save_ggg_tokens(&serde_json::to_string(&updated).map_err(|e| e.to_string())?)?;
    Ok(tok.access_token)
}

async fn wait_for_oauth_callback(listener: TcpListener) -> Result<(String, String), String> {
    let (mut stream, _) = listener
        .accept()
        .await
        .map_err(|e| format!("OAuth callback accept error: {e}"))?;

    let mut buf = [0u8; 4096];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| format!("OAuth callback read error: {e}"))?;
    let req = String::from_utf8_lossy(&buf[..n]);

    let first_line = req.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("");
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");

    let mut code = None;
    let mut state = None;
    let mut err = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "code" => code = Some(v.to_string()),
                "state" => state = Some(v.to_string()),
                "error" => err = Some(v.to_string()),
                _ => {}
            }
        }
    }

    let html = if code.is_some() {
        "<html><body style='background:#0d0d10;color:#e6e1d6;font-family:sans-serif;padding:40px'><h2>PoE2 AI Assistant connected</h2><p>You can close this tab and return to the app.</p></body></html>"
    } else {
        "<html><body style='background:#0d0d10;color:#eb6b6b;font-family:sans-serif;padding:40px'><h2>Authorization cancelled</h2></body></html>"
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(response.as_bytes()).await;

    if let Some(e) = err {
        return Err(format!("GGG OAuth denied: {e}"));
    }
    match (code, state) {
        (Some(c), Some(s)) => Ok((c, s)),
        _ => Err("Missing code/state in GGG OAuth callback".to_string()),
    }
}

fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn generate_pkce_verifier() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let seed1 = Sha256::digest(format!("poe2-pkce-{nanos}-{pid}-a").as_bytes());
    let seed2 = Sha256::digest(format!("poe2-pkce-{nanos}-{pid}-b").as_bytes());
    let mut combined = Vec::with_capacity(64);
    combined.extend_from_slice(&seed1);
    combined.extend_from_slice(&seed2);
    URL_SAFE_NO_PAD.encode(&combined[..48])
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
