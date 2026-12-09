use crate::data::Paths;
#[cfg(not(target_os = "android"))]
use crate::resources::ytdlp;
use anyhow::{Context, Result, bail, ensure};
#[cfg(not(target_os = "android"))]
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::header::{AUTHORIZATION, COOKIE, HeaderMap, HeaderValue};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
#[cfg(not(target_os = "android"))]
use sha2::Sha256;
#[cfg(not(target_os = "android"))]
use std::time::Duration;
use std::{collections::BTreeMap, sync::Arc};
#[cfg(not(target_os = "android"))]
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Clone, Default)]
pub struct Account {
    cookies: Arc<BTreeMap<String, String>>,
    pub oauth: Option<Arc<OAuth>>,
}
#[cfg(not(target_os = "android"))]
pub struct OAuth {
    id: String,
    secret: String,
    refresh: String,
    token: tokio::sync::Mutex<(String, std::time::Instant)>,
}
#[cfg(target_os = "android")]
pub struct OAuth {
    pub account: String,
}
impl Account {
    pub fn active(&self) -> bool {
        !self.cookies.is_empty() || self.oauth.is_some()
    }
    pub fn web(&self) -> bool {
        !self.cookies.is_empty()
    }
    #[cfg(target_os = "android")]
    pub async fn browser(paths: &Paths, browser: &str) -> Result<Self> {
        let saved = paths.tools.join("session.txt");
        if browser == "import" {
            let chosen = crate::android::document("cookies")
                .await?
                .context("No se eligió un archivo")?;
            let text = tokio::fs::read_to_string(&chosen).await?;
            let _ = tokio::fs::remove_file(chosen).await;
            let account = Self::from_cookie_text(&text)?;
            let mut filtered = String::from("# Netscape HTTP Cookie File\n");
            for line in text.lines().filter(|s| {
                matches!(
                    s.trim_start_matches("#HttpOnly_")
                        .split('\t')
                        .next()
                        .unwrap_or("")
                        .trim_start_matches('.'),
                    "youtube.com" | "www.youtube.com"
                )
            }) {
                filtered.push_str(line);
                filtered.push('\n');
            }
            tokio::fs::write(saved, filtered).await?;
            return Ok(account);
        }
        Self::from_cookie_text(&tokio::fs::read_to_string(saved).await?)
    }
    #[cfg(not(target_os = "android"))]
    pub async fn browser(paths: &Paths, browser: &str) -> Result<Self> {
        ensure!(
            ["firefox", "chrome", "edge", "brave"].contains(&browser),
            "Navegador no admitido"
        );
        let mut invalid = None;
        let mut failed = None;
        for spec in browser_specs(browser) {
            match Self::extract(paths, &spec, browser).await {
                Ok(text) => match Self::from_cookie_text(&text) {
                    Ok(account) => return Ok(account),
                    Err(e) => invalid = Some(e),
                },
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        if let Some(e) = invalid {
            return Err(e);
        }
        if let Some(e) = failed {
            return Err(e);
        }
        Err(anyhow::anyhow!("No se pudo abrir la sesión de {browser}"))
    }
    #[cfg(not(target_os = "android"))]
    async fn extract(paths: &Paths, spec: &str, browser: &str) -> Result<String> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("session.txt");
        let out = tokio::time::timeout(
            Duration::from_secs(70),
            ytdlp(paths)?
                .args(["--cookies-from-browser", spec, "--cookies"])
                .arg(&file)
                .args([
                    "--flat-playlist",
                    "--playlist-items",
                    "1",
                    "--skip-download",
                    "--quiet",
                    "https://www.youtube.com/feed/subscriptions",
                ])
                .output(),
        )
        .await??;
        ensure!(
            out.status.success(),
            "No se pudo abrir la sesión de {browser}. Comprobá el perfil, el llavero y que hayas iniciado sesión en YouTube."
        );
        Ok(tokio::fs::read_to_string(file).await?)
    }
    fn from_cookie_text(text: &str) -> Result<Self> {
        let mut cookies = BTreeMap::new();
        for line in text.lines() {
            let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
            let f: Vec<_> = line.splitn(7, '\t').collect();
            if f.len() == 7
                && matches!(
                    f[0].trim_start_matches('.'),
                    "youtube.com" | "www.youtube.com"
                )
                && f[2] == "/"
            {
                cookies.insert(f[5].to_owned(), f[6].to_owned());
            }
        }
        ensure!(
            cookies.contains_key("SAPISID") || cookies.contains_key("__Secure-3PAPISID"),
            "No hay una sesión de YouTube en ese perfil. Abrí youtube.com en ese navegador e iniciá sesión; si ya la tenías, desbloqueá el llavero del sistema."
        );
        Ok(Self {
            cookies: Arc::new(cookies),
            oauth: None,
        })
    }
    pub fn headers(&self) -> Result<HeaderMap> {
        let mut h = HeaderMap::new();
        if !self.web() {
            return Ok(h);
        }
        let t = chrono::Utc::now().timestamp();
        let mut cookie = HeaderValue::from_str(
            &self
                .cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        )?;
        cookie.set_sensitive(true);
        h.insert(COOKIE, cookie);
        let mut auth = Vec::new();
        for (name, prefix) in [
            ("SAPISID", "SAPISIDHASH"),
            ("__Secure-1PAPISID", "SAPISID1PHASH"),
            ("__Secure-3PAPISID", "SAPISID3PHASH"),
        ] {
            if let Some(v) = self.cookies.get(name).or_else(|| {
                (name == "SAPISID")
                    .then(|| self.cookies.get("__Secure-3PAPISID"))
                    .flatten()
            }) {
                let digest = Sha1::digest(format!("{t} {v} https://www.youtube.com"));
                auth.push(format!("{prefix} {t}_{digest:x}"));
            }
        }
        let mut val = HeaderValue::from_str(&auth.join(" "))?;
        val.set_sensitive(true);
        h.insert(AUTHORIZATION, val);
        h.insert(
            "x-origin",
            HeaderValue::from_static("https://www.youtube.com"),
        );
        Ok(h)
    }
}

/// Chromium keeps its cookie key in the desktop keyring. yt-dlp guesses the
/// keyring from the desktop environment, which fails on Wayland compositors it
/// does not recognise (Hyprland, Sway...). Try the keyrings explicitly instead
/// of leaving those users without a session.
#[cfg(not(target_os = "android"))]
fn browser_specs(browser: &str) -> Vec<String> {
    let mut specs = vec![browser.to_owned()];
    if cfg!(target_os = "linux") && browser != "firefox" {
        specs.push(format!("{browser}+gnomekeyring"));
        specs.push(format!("{browser}+kwallet"));
    }
    specs
}
#[cfg(not(target_os = "android"))]
impl OAuth {
    pub async fn login(http: &reqwest::Client, id: String, secret: String) -> Result<Account> {
        ensure!(
            !id.trim().is_empty(),
            "Ingresá el ID de cliente de escritorio"
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let redirect = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
        let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let auth = url::Url::parse_with_params(
            "https://accounts.google.com/o/oauth2/v2/auth",
            &[
                ("client_id", id.as_str()),
                ("redirect_uri", &redirect),
                ("response_type", "code"),
                ("scope", "https://www.googleapis.com/auth/youtube.force-ssl"),
                ("access_type", "offline"),
                ("prompt", "consent"),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )?;
        webbrowser::open(auth.as_str())?;
        let (mut socket, _) =
            tokio::time::timeout(Duration::from_secs(180), listener.accept()).await??;
        let mut buf = [0; 8192];
        let n = tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await??;
        let line = std::str::from_utf8(&buf[..n])?
            .lines()
            .next()
            .context("Retorno OAuth vacío")?;
        let url = url::Url::parse(&redirect)?
            .join(line.split_whitespace().nth(1).context("Retorno inválido")?)?;
        let params: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        ensure!(
            params.get("state") == Some(&state),
            "Firma de retorno OAuth inválida"
        );
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nYa pod\xc3\xa9s volver a YT Escritorio.").await?;
        let code = params.get("code").context("No se autorizó la cuenta")?;
        let r: Value = http
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("client_id", &id),
                ("client_secret", &secret),
                ("code", code),
                ("redirect_uri", &redirect),
                ("code_verifier", &verifier),
                ("grant_type", &"authorization_code".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let token = r["access_token"]
            .as_str()
            .context("Google no entregó el token")?
            .to_string();
        Ok(Account {
            cookies: Default::default(),
            oauth: Some(Arc::new(Self {
                id,
                secret,
                refresh: r["refresh_token"].as_str().unwrap_or_default().into(),
                token: tokio::sync::Mutex::new((token, std::time::Instant::now())),
            })),
        })
    }
    async fn access_token(&self, http: &reqwest::Client, rejected: Option<&str>) -> Result<String> {
        let mut lock = self.token.lock().await;
        if lock.1.elapsed() > Duration::from_secs(3200) || rejected == Some(lock.0.as_str()) {
            ensure!(
                !self.refresh.is_empty(),
                "Volvé a iniciar sesión con Google."
            );
            let r: Value = http
                .post("https://oauth2.googleapis.com/token")
                .form(&[
                    ("client_id", &self.id),
                    ("client_secret", &self.secret),
                    ("refresh_token", &self.refresh),
                    ("grant_type", &"refresh_token".into()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            *lock = (
                r["access_token"]
                    .as_str()
                    .context("Volvé a iniciar sesión")?
                    .into(),
                std::time::Instant::now(),
            );
        }
        Ok(lock.0.clone())
    }
}

#[cfg(target_os = "android")]
impl OAuth {
    fn for_account(account: String) -> Option<Account> {
        (!account.is_empty()).then(|| Account {
            oauth: Some(Arc::new(Self { account })),
            ..Account::default()
        })
    }

    pub fn remembered() -> Result<Option<Account>> {
        Ok(Self::for_account(crate::android::call("googleSaved", "")?))
    }

    pub async fn connect(http: &reqwest::Client) -> Result<Option<Account>> {
        #[derive(serde::Deserialize)]
        struct Grant {
            account: String,
            token: String,
        }
        let grant =
            tokio::task::spawn_blocking(|| crate::android::call("googleConnect", "")).await??;
        // Dismissing Google's account or consent screen leaves the current session intact.
        if grant.is_empty() {
            return Ok(None);
        }
        let grant: Grant = serde_json::from_str(&grant)?;
        // Verify access to YouTube itself before replacing a previously working account.
        let r = http
            .get("https://www.googleapis.com/youtube/v3/channels")
            .query(&[
                ("part", "id"),
                ("mine", "true"),
                ("maxResults", "1"),
                ("fields", "kind"),
            ])
            .bearer_auth(grant.token)
            .send()
            .await?;
        ensure!(
            Self::response(r).await?["kind"] == "youtube#channelListResponse",
            "YouTube no pudo confirmar el acceso a esta cuenta."
        );
        Ok(Self::for_account(grant.account))
    }

    async fn access_token(&self, _: &reqwest::Client, rejected: Option<&str>) -> Result<String> {
        let args =
            json!({"account": self.account, "rejected": rejected.unwrap_or_default()}).to_string();
        tokio::task::spawn_blocking(move || crate::android::call("googleToken", &args)).await?
    }
}

impl OAuth {
    pub async fn call(
        &self,
        http: &reqwest::Client,
        method: reqwest::Method,
        path: &str,
        params: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value> {
        let url = format!("https://www.googleapis.com/youtube/v3/{path}");
        let request = |token: &str| {
            let req = http
                .request(method.clone(), &url)
                .query(params)
                .bearer_auth(token);
            if let Some(b) = &body {
                req.json(b)
            } else {
                req
            }
        };
        let token = self.access_token(http, None).await?;
        let mut r = request(&token).send().await?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED {
            let fresh = self.access_token(http, Some(&token)).await?;
            r = request(&fresh).send().await?;
        }
        Self::response(r).await
    }

    async fn response(r: reqwest::Response) -> Result<Value> {
        let status = r.status();
        let text = r.text().await?;
        let v: Value = serde_json::from_str(&text).unwrap_or(json!(null));
        if !status.is_success() {
            if v.pointer("/error/errors/0/reason").and_then(Value::as_str)
                == Some("accessNotConfigured")
                || v["error"]["details"]
                    .as_array()
                    .is_some_and(|xs| xs.iter().any(|x| x["reason"] == "SERVICE_DISABLED"))
            {
                bail!(
                    "El proyecto de YT Escritorio todavía no tiene habilitada la API de YouTube en Google."
                );
            }
            bail!(
                "{}",
                v.pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or(status.as_str())
            );
        }
        Ok(v)
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::browser_specs;

    #[test]
    fn chromium_retries_every_desktop_keyring() {
        assert_eq!(browser_specs("firefox"), ["firefox"]);
        let specs = browser_specs("brave");
        assert_eq!(specs[0], "brave");
        if cfg!(target_os = "linux") {
            assert_eq!(specs[1..], ["brave+gnomekeyring", "brave+kwallet"]);
        } else {
            assert_eq!(specs.len(), 1);
        }
    }
}
