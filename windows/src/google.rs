pub use crate::oauth::Reconnect;
use crate::oauth::{
    Attempt, Callback, http, oauth_error, refresh_error, revoke_request, token_response,
};
use crate::{model::*, sign_in_page::Outcome, sync::*};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufReader, Read},
    net::TcpListener,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use url::Url;
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
use zeroize::{Zeroize, Zeroizing};

const TOKEN: &str = "https://oauth2.googleapis.com/token";
const API: &str = "https://www.googleapis.com/drive/v3";

#[derive(Deserialize)]
struct Config {
    installed: Client,
}
#[derive(Deserialize, Serialize)]
pub struct Client {
    client_id: String,
    client_secret: String,
}
#[derive(Deserialize, Serialize)]
struct Session {
    client: Client,
    refresh: String,
    email: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    avatar: Option<String>,
}

const DESKTOP_ID: &str = include_str!(concat!(env!("OUT_DIR"), "/desktop-id.txt"));
const DESKTOP_SECRET: &str = include_str!(concat!(env!("OUT_DIR"), "/desktop-secret.txt"));
pub fn desktop_client(path: &Path) -> Result<Client> {
    if !DESKTOP_ID.is_empty() {
        return Ok(Client {
            client_id: DESKTOP_ID.into(),
            client_secret: DESKTOP_SECRET.into(),
        });
    }
    let bytes = fs::read(path).context(tr!(
        "В этой сборке не настроен вход Google. Нужна конфигурация Cotes Desktop.",
        "Google sign-in is not configured in this build. A Cotes Desktop configuration is required."
    ))?;
    let Config { installed } = serde_json::from_slice(&bytes).context(tr!(
        "Некорректная конфигурация Google Desktop",
        "Invalid Google Desktop configuration"
    ))?;
    ensure!(
        installed.client_id.ends_with(".apps.googleusercontent.com")
            && !installed.client_secret.trim().is_empty(),
        tr!(
            "Проверьте параметры клиента Google",
            "Check the Google client settings"
        )
    );
    Ok(installed)
}
pub struct Profile {
    pub email: String,
    pub name: String,
    pub avatar: Option<image::RgbaImage>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.refresh.zeroize();
    }
}
impl Session {
    fn profile(mut self) -> Profile {
        let avatar = self.avatar.take().and_then(|s| {
            let bytes = URL_SAFE_NO_PAD.decode(s).ok()?;
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .ok()?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(2048);
            limits.max_image_height = Some(2048);
            reader.limits(limits);
            Some(reader.decode().ok()?.thumbnail(96, 96).to_rgba8())
        });
        Profile {
            email: std::mem::take(&mut self.email),
            name: std::mem::take(&mut self.name),
            avatar,
        }
    }
}
fn decode_session(data: &[u8]) -> Result<Session> {
    let plain = Zeroizing::new(protect(&mut data.to_vec(), false).context(tr!(
        "Windows не смогла открыть сеанс Google в этом профиле",
        "Windows could not open the Google session for this user"
    ))?);
    let mut session: Session = serde_json::from_slice(&plain).context(tr!(
        "Файл сеанса Google повреждён",
        "The Google session file is damaged"
    ))?;
    ensure!(
        !session.refresh.is_empty() && !session.email.is_empty(),
        tr!("Неполные данные сеанса Google", "Incomplete Google session")
    );
    if !DESKTOP_ID.is_empty() {
        ensure!(
            session.client.client_id == DESKTOP_ID,
            tr!(
                "Сеанс создан другим клиентом. Войдите снова.",
                "This session belongs to another client. Sign in again."
            )
        );
        session.client.client_secret = DESKTOP_SECRET.into();
    }
    Ok(session)
}

fn save_session(path: &Path, session: &Session) -> Result<()> {
    let mut plain = Zeroizing::new(serde_json::to_vec(session)?);
    atomic(path, &protect(&mut plain, true)?).context(tr!(
        "Не удалось сохранить вход Google",
        "Could not save the Google session"
    ))
}

pub fn restore(path: &Path, library: &Path, book: &Book) -> Result<Option<Profile>> {
    crate::session::restore(path, library, book, |data| {
        let session = decode_session(data)?;
        Ok((session.email.clone(), session.profile()))
    })
}

// Old portable folders can outlive a logout in an earlier version. Only
// reconnect their session after a user action and an exact account match.
pub fn recover(path: &Path, old: &Path, owner: Option<&str>) -> Result<Profile> {
    let session = decode_session(&fs::read(old)?)?;
    ensure!(
        Some(session.email.as_str()) == owner,
        tr!(
            "Эта копия относится к другому аккаунту",
            "This backup belongs to a different account"
        )
    );
    save_session(path, &session)?;
    Ok(session.profile())
}

fn protect(data: &mut [u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI allocates the output buffer for the current Windows user.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let buffer = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = buffer.to_vec();
        buffer.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

pub fn revoke(path: &Path, owner: Option<&str>) -> Result<()> {
    let s = decode_session(&fs::read(path)?)?;
    ensure!(
        Some(s.email.as_str()) == owner,
        tr!("Аккаунт не совпадает", "Account mismatch")
    );
    revoke_request(&s.refresh)
}

pub fn login(client: Client, path: &Path, owner: Option<&str>) -> Result<Profile> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let attempt = Attempt::new(listener.local_addr()?.port())?;
    let url = attempt.authorization(&client.client_id)?;
    webbrowser::open(url.as_str()).map_err(|_| {
        anyhow::anyhow!(tr!(
            "Не удалось открыть браузер",
            "Could not open your browser"
        ))
    })?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        ensure!(
            Instant::now() < deadline,
            tr!("Время входа истекло", "Sign-in timed out")
        );
        let socket = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let Some(callback) = attempt.receive(&socket, deadline) else {
            continue;
        };
        drop(listener);
        let cancelled = matches!(callback, Callback::Cancelled);
        let result = (|| {
            ensure!(!cancelled, tr!("Вход отменён", "Sign-in cancelled"));
            let Callback::Code(code) = callback else {
                bail!(tr!(
                    "Google не подтвердил вход",
                    "Google did not confirm sign-in"
                ))
            };
            let tokens = http()
                .post(TOKEN)
                .send_form(&[
                    ("code", code.as_str()),
                    ("client_id", &client.client_id),
                    ("client_secret", &client.client_secret),
                    ("redirect_uri", &attempt.redirect),
                    ("grant_type", "authorization_code"),
                    ("code_verifier", &attempt.verifier),
                ])
                .map_err(oauth_error)?;
            let tokens = token_response(tokens)?;
            finish_login(client, path, owner, tokens)
        })();
        let outcome = match &result {
            Ok(_) => Outcome::Success,
            Err(_) if cancelled => Outcome::Cancelled,
            Err(_) => Outcome::Error,
        };
        // Closing the browser tab must not undo a completed sign-in.
        if socket
            .set_write_timeout(Some(Duration::from_secs(2)))
            .is_ok()
        {
            let _ = outcome.respond(socket);
        }
        return result;
    }
}

struct Google {
    http: ureq::Agent,
    bearer: String,
    #[cfg(test)]
    test_origin: Option<String>,
}
impl Drop for Google {
    fn drop(&mut self) {
        self.bearer.zeroize();
    }
}
impl Google {
    fn new(v: &Value) -> Result<Self> {
        Ok(Self {
            http: http(),
            #[cfg(test)]
            test_origin: None,
            bearer: format!(
                "Bearer {}",
                v["access_token"]
                    .as_str()
                    .context(tr!("Нет токена Google", "Missing Google access token"))?
            ),
        })
    }
    fn request(&self, method: &str, url: &str) -> ureq::Request {
        #[cfg(test)]
        let local = self
            .test_origin
            .as_ref()
            .map(|origin| url.replacen("https://www.googleapis.com", origin, 1));
        #[cfg(test)]
        let url = local.as_deref().unwrap_or(url);
        self.http
            .request(method, url)
            .set("Authorization", &self.bearer)
    }
    fn profile(&self) -> Result<(String, String, Option<String>)> {
        let v: Value = self
            .request("GET", &format!("{API}/about"))
            .query("fields", "user(displayName,emailAddress,photoLink)")
            .call()
            .map_err(drive_error)?
            .into_json()
            .context(tr!(
                "Не удалось прочитать профиль Google",
                "Could not read your Google profile"
            ))?;
        let email = v["user"]["emailAddress"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context(tr!(
                "Нет адреса Google",
                "Google did not provide an email address"
            ))?
            .to_owned();
        let name = v["user"]["displayName"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let avatar = v["user"]["photoLink"].as_str().and_then(|link| {
            let url = Url::parse(link).ok()?;
            if url.scheme() != "https" || !url.host_str()?.ends_with(".googleusercontent.com") {
                return None;
            }
            // Never forward the Drive Authorization header to the photo host.
            let response = self
                .http
                .get(link)
                .timeout(Duration::from_secs(5))
                .call()
                .ok()?;
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(524289)
                .read_to_end(&mut bytes)
                .ok()?;
            (bytes.len() <= 524288).then(|| URL_SAFE_NO_PAD.encode(bytes))
        });
        Ok((email, name, avatar))
    }
}

fn finish_login(
    client: Client,
    path: &Path,
    owner: Option<&str>,
    tokens: Value,
) -> Result<Profile> {
    let (email, name, avatar) = Google::new(&tokens)?.profile()?;
    ensure!(
        owner.is_none_or(|o| o == email),
        tr!(
            "Эти заметки связаны с другим аккаунтом",
            "These notes belong to a different account"
        )
    );
    let refresh = tokens["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context(tr!(
            "Нет разрешения на фоновый обмен",
            "Background access was not granted"
        ))?
        .into();
    let session = Session {
        client,
        refresh,
        email,
        name,
        avatar,
    };
    save_session(path, &session)?;
    Ok(session.profile())
}
pub fn sync(
    path: &Path,
    book: &mut Book,
    progress: impl FnMut(usize, usize, Vec<Note>),
) -> Result<()> {
    let mut s = decode_session(&fs::read(path).context(tr!(
        "Не удалось прочитать сеанс Google",
        "Could not read the Google session"
    ))?)?;
    ensure!(
        book.owner.as_ref() == Some(&s.email),
        tr!("Войдите снова", "Sign in again")
    );
    let response = http()
        .post(TOKEN)
        .send_form(&[
            ("client_id", &s.client.client_id),
            ("client_secret", &s.client.client_secret),
            ("refresh_token", &s.refresh),
            ("grant_type", "refresh_token"),
        ])
        .map_err(|error| refresh_error(path, error))?;
    let tokens = token_response(response)?;
    let drive = Google::new(&tokens)?;
    if let Some(next) = tokens["refresh_token"]
        .as_str()
        .filter(|v| !v.is_empty() && *v != s.refresh)
    {
        s.refresh.zeroize();
        s.refresh = next.to_owned();
        save_session(path, &s)?;
    }
    run_sync(book, &drive, progress)
}

impl Drive for Google {
    fn list(&self) -> Result<BTreeMap<String, Remote>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct File {
            id: String,
            name: String,
            app_properties: Option<BTreeMap<String, String>>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            files: Vec<File>,
            next_page_token: Option<String>,
            incomplete_search: Option<bool>,
        }
        let mut out = BTreeMap::<String, Remote>::new();
        let mut next = None::<String>;
        let mut pages = std::collections::BTreeSet::new();
        loop {
            let mut req = self
                .request("GET", &format!("{API}/files"))
                .query("spaces", "appDataFolder")
                .query("pageSize", "1000")
                .query(
                    "fields",
                    "nextPageToken,incompleteSearch,files(id,name,appProperties)",
                );
            if let Some(p) = next {
                ensure!(
                    pages.insert(p.clone()),
                    tr!(
                        "Drive повторил страницу списка",
                        "Drive returned the same page twice"
                    )
                );
                req = req.query("pageToken", &p)
            }
            let page: Page = serde_json::from_reader(BufReader::new(
                req.call().map_err(drive_error)?.into_reader(),
            ))?;
            ensure!(
                page.incomplete_search != Some(true),
                tr!(
                    "Drive вернул неполный список",
                    "Drive returned an incomplete file list"
                )
            );
            for f in page.files {
                let (Some(k), Some(props)) = (f.name.strip_suffix(".json"), f.app_properties)
                else {
                    continue;
                };
                let Some(changed) = props.get("changed").and_then(|v| v.parse::<i64>().ok()) else {
                    continue;
                };
                if changed <= 0 || out.get(k).is_some_and(|r| r.changed >= changed) {
                    continue;
                }
                out.insert(
                    k.into(),
                    Remote {
                        file: f.id,
                        changed,
                        deleted: props.get("deleted").is_some_and(|s| s == "1"),
                    },
                );
            }
            next = page.next_page_token.filter(|v| !v.is_empty());
            if next.is_none() {
                break;
            }
        }
        Ok(out)
    }
    fn read_batch(&self, files: &[&Remote]) -> Vec<Result<Note>> {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = files
                .iter()
                .map(|r| scope.spawn(move || self.read(r)))
                .collect();
            jobs.into_iter()
                .map(|job| {
                    job.join().unwrap_or_else(|_| {
                        Err(anyhow::anyhow!(tr!(
                            "Загрузка прервана",
                            "Download interrupted"
                        )))
                    })
                })
                .collect()
        })
    }
    fn read(&self, r: &Remote) -> Result<Note> {
        let resp = self
            .request("GET", &format!("{API}/files/{}?alt=media", r.file))
            .call()
            .map_err(drive_error)?;
        let mut data: Value = serde_json::from_reader(BufReader::new(resp.into_reader()))?;
        // Android uses the filename and Drive properties for legacy notes.
        let obj = data
            .as_object_mut()
            .context(tr!("Некорректный формат заметки", "Invalid note format"))?;
        obj.insert("changed".into(), json!(r.changed));
        obj.entry("updated").or_insert(json!(r.changed));
        let updated = obj["updated"].clone();
        obj.entry("created").or_insert(updated);
        obj.entry("title").or_insert(json!(""));
        obj.entry("content").or_insert(json!(""));
        obj.entry("pinned").or_insert(json!(false));
        // SyncManager on Android derives the ID from the Drive filename.
        obj.insert("id".into(), json!(""));
        Ok(serde_json::from_value(data)?)
    }
    fn write(&self, key: &str, t: i64, n: Option<&Note>, existing: Option<&Remote>) -> Result<()> {
        let mut meta = json!({"appProperties":{"changed":t.to_string()}});
        if n.is_none() {
            meta["appProperties"]["deleted"] = json!("1")
        } else if existing.is_some() {
            meta["appProperties"]["deleted"] = Value::Null
        }
        let mut url = "https://www.googleapis.com/upload/drive/v3/files".to_string();
        let method = if let Some(r) = existing {
            url.push('/');
            url.push_str(&r.file);
            "PATCH"
        } else {
            meta["name"] = json!(format!("{key}.json"));
            meta["parents"] = json!(["appDataFolder"]);
            "POST"
        };
        let boundary = id();
        let body = n
            .map(serde_json::to_string)
            .transpose()?
            .unwrap_or_else(|| "{}".into());
        let part = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n");
        let data = format!("{part}{meta}\r\n{part}{body}\r\n--{boundary}--\r\n");
        let mut request = self.request(method, &url);
        // Android can update a file while a large first sync is in progress.
        if let Some(r) = existing {
            let current = self
                .request("GET", &format!("{API}/files/{}", r.file))
                .query("fields", "appProperties")
                .call()
                .map_err(drive_error)?;
            if let Some(tag) = current.header("ETag") {
                request = request.set("If-Match", tag);
            }
            let props: Value = current.into_json()?;
            ensure!(
                props["appProperties"]["changed"] == r.changed.to_string()
                    && (props["appProperties"]["deleted"] == "1") == r.deleted,
                tr!(
                    "Заметка в Drive изменилась. Повторите обмен.",
                    "This note changed in Drive. Sync again."
                )
            );
        }
        let response = request
            .query("uploadType", "multipart")
            .query("fields", "id")
            .set(
                "Content-Type",
                &format!("multipart/related; boundary={boundary}"),
            )
            .send_bytes(data.as_bytes())
            .map_err(drive_error)?;
        if response.status() >= 300 {
            bail!(tr!(
                "Drive не подтвердил запись",
                "Drive did not confirm the upload"
            ))
        }
        Ok(())
    }
}

fn drive_error(err: ureq::Error) -> anyhow::Error {
    match err {
        ureq::Error::Status(status, _) => {
            let hint = match status {
                401 => tr!("Войдите в Google повторно", "Sign in to Google again"),
                403 => tr!(
                    "Проверьте разрешение Cotes на доступ к Google Drive",
                    "Check that Cotes can access Google Drive"
                ),
                404 | 412 => tr!(
                    "Файл изменился, повторите синхронизацию",
                    "File changed. Sync again."
                ),
                429 | 500..=599 => tr!(
                    "Google Drive временно недоступен",
                    "Google Drive is temporarily unavailable"
                ),
                _ => tr!(
                    "Запрос к Google Drive отклонён",
                    "Google Drive rejected the request"
                ),
            };
            anyhow::anyhow!("{hint} (HTTP {status})")
        }
        ureq::Error::Transport(_) => anyhow::anyhow!(tr!(
            "Ошибка сети Google Drive",
            "Google Drive connection failed"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_pages_legacy_download_and_conditional_upload() -> Result<()> {
        use std::io::{BufRead, Write};
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let mut drive = Google::new(&json!({"access_token":"fixture"}))?;
        drive.test_origin = Some(format!("http://{}", listener.local_addr()?));
        let server = std::thread::spawn(move || -> Result<()> {
            for (step, reply) in [
                r#"{"files":[],"nextPageToken":"next"}"#,
                r#"{"files":[{"id":"remote","name":"a.json","appProperties":{"changed":"20"}}]}"#,
                r#"{"title":"Android","content":"fixture","pinned":true}"#,
                r#"{"appProperties":{"changed":"20"}}"#,
                r#"{"id":"remote"}"#,
                r#"{"files":[],"incompleteSearch":true}"#,
            ]
            .iter()
            .enumerate()
            {
                let (mut socket, _) = listener.accept()?;
                socket.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut reader = BufReader::new(&socket);
                let mut line = String::new();
                reader.read_line(&mut line)?;
                let mut len = 0;
                let mut headers = String::new();
                loop {
                    let mut h = String::new();
                    ensure!(reader.read_line(&mut h)? > 0);
                    if h.trim().is_empty() {
                        break;
                    }
                    let h = h.to_ascii_lowercase();
                    if let Some(n) = h.strip_prefix("content-length:") {
                        len = n.trim().parse()?
                    }
                    headers.push_str(&h);
                }
                ensure!(headers.contains("authorization: bearer fixture"));
                match step {
                    0 | 1 | 5 => {
                        assert!(line.contains("spaces=appDataFolder"));
                        assert_eq!(line.contains("pageToken=next"), step == 1);
                    }
                    2 => assert!(line.contains("/remote?alt=media")),
                    3 => assert!(line.contains("/remote?fields=appProperties")),
                    4 => {
                        assert!(line.starts_with("PATCH /upload/drive/v3/files/remote?"));
                        assert!(headers.contains("if-match: fixture"));
                        let mut body = vec![0; len];
                        reader.read_exact(&mut body)?;
                        let body = String::from_utf8(body)?;
                        assert!(body.contains("Windows") && body.contains(r#""changed":"21""#));
                    }
                    _ => unreachable!(),
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nETag: fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    reply.len(),
                    reply
                )?;
            }
            Ok(())
        });
        let mut b = Book::default();
        run_sync(&mut b, &drive, |_, _, _| {})?;
        let n = b.notes.get_mut("a").unwrap();
        assert!(n.pinned && n.changed == 20 && n.created == 20);
        n.title = "Windows".into();
        n.changed = 21;
        drive.write(
            "a",
            21,
            Some(n),
            Some(&Remote {
                file: "remote".into(),
                changed: 20,
                deleted: false,
            }),
        )?;
        assert!(drive.list().is_err());
        server.join().unwrap()
    }

    #[test]
    fn dpapi_roundtrip_and_local_logout() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("google-session.dat");
        let session = Session {
            client: Client {
                client_id: DESKTOP_ID.to_owned(),
                client_secret: "fixture".into(),
            },
            email: "test@example.invalid".into(),
            refresh: "fixture-for-local-storage".into(),
            name: String::new(),
            avatar: None,
        };
        save_session(&path, &session)?;
        let bytes = fs::read(&path)?;
        assert!(
            !bytes
                .windows(session.refresh.len())
                .any(|w| w == session.refresh.as_bytes())
        );
        assert!(decode_session(&bytes)?.refresh == session.refresh);
        crate::session::sign_out(&path)?;
        assert!(fs::read(path)?.is_empty());
        Ok(())
    }
}
