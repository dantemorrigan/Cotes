use crate::{model::*, sign_in_page::Outcome, sync::*};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read},
    net::TcpListener,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use url::Url;
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

const TOKEN: &str = "https://oauth2.googleapis.com/token";
const API: &str = "https://www.googleapis.com/drive/v3";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";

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

const EMBEDDED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/desktop.json"));
pub fn desktop_client(path: &Path) -> Result<Client> {
    let bytes = if EMBEDDED.is_empty() {
        fs::read(path)
            .context("В этой сборке не настроен вход Google. Нужна конфигурация Cotes Desktop.")?
    } else {
        EMBEDDED.to_vec()
    };
    let Config { installed } =
        serde_json::from_slice(&bytes).context("Некорректная конфигурация Google Desktop")?;
    ensure!(
        installed.client_id.ends_with(".apps.googleusercontent.com")
            && !installed.client_secret.trim().is_empty(),
        "Проверьте параметры клиента Google"
    );
    Ok(installed)
}
pub struct Profile {
    pub email: String,
    pub name: String,
    pub avatar: Option<image::RgbaImage>,
}
impl Session {
    fn profile(self) -> Profile {
        let avatar = self.avatar.and_then(|s| {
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
            email: self.email,
            name: self.name,
            avatar,
        }
    }
}
fn decode_session(data: &[u8]) -> Result<Session> {
    let plain = protect(&mut data.to_vec(), false)
        .context("Windows не смогла открыть сеанс Google в этом профиле")?;
    let session: Session =
        serde_json::from_slice(&plain).context("Файл сеанса Google повреждён")?;
    ensure!(
        !session.refresh.is_empty() && !session.email.is_empty(),
        "Неполные данные сеанса Google"
    );
    Ok(session)
}

fn save_session(path: &Path, session: &Session) -> Result<()> {
    atomic(path, &protect(&mut serde_json::to_vec(session)?, true)?)
        .context("Не удалось сохранить вход Google")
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
        "Эта копия относится к другому аккаунту"
    );
    save_session(path, &session)?;
    Ok(session.profile())
}

#[derive(Debug)]
pub struct Reconnect;
impl std::fmt::Display for Reconnect {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Срок доступа истёк. Войдите в Google снова.")
    }
}
impl std::error::Error for Reconnect {}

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
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

fn http() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(35))
        .redirects(0)
        .build()
}
pub fn login(client: Client, path: &Path, owner: Option<&str>) -> Result<Profile> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let redirect = format!("http://{}/", listener.local_addr()?);
    let state = id();
    let verifier = id() + &id();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client.client_id.as_str()),
        ("redirect_uri", &redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("state", &state),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    webbrowser::open(url.as_str())?;
    let start = Instant::now();
    loop {
        ensure!(start.elapsed().as_secs() < 180, "Время входа истекло");
        let socket = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        socket.set_nonblocking(false)?;
        socket.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut line = String::new();
        if BufReader::new((&socket).take(8192))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let Some(target) = line
            .strip_prefix("GET ")
            .and_then(|s| s.split_whitespace().next())
            .filter(|s| s.starts_with("/?"))
        else {
            continue;
        };
        let callback = Url::parse(&redirect)?.join(target)?;
        let args: BTreeMap<_, _> = callback.query_pairs().collect();
        if args.get("state").map(|s| s.as_ref()) != Some(&state) {
            continue;
        }
        drop(listener);
        let cancelled = args.get("error").is_some_and(|e| e == "access_denied");
        let result = (|| {
            ensure!(!cancelled, "Вход отменён");
            ensure!(!args.contains_key("error"), "Google не подтвердил вход");
            let code = args
                .get("code")
                .filter(|s| !s.is_empty())
                .context("Google не передал код входа")?;
            let tokens = http()
                .post(TOKEN)
                .send_form(&[
                    ("code", code.as_ref()),
                    ("client_id", &client.client_id),
                    ("client_secret", &client.client_secret),
                    ("redirect_uri", &redirect),
                    ("grant_type", "authorization_code"),
                    ("code_verifier", &verifier),
                ])?
                .into_json()?;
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
}
impl Google {
    fn new(v: &Value) -> Result<Self> {
        Ok(Self {
            http: http(),
            bearer: format!(
                "Bearer {}",
                v["access_token"].as_str().context("Нет токена Google")?
            ),
        })
    }
    fn request(&self, method: &str, url: &str) -> ureq::Request {
        self.http
            .request(method, url)
            .set("Authorization", &self.bearer)
    }
    fn profile(&self) -> Result<(String, String, Option<String>)> {
        let v: Value = self
            .request("GET", &format!("{API}/about"))
            .query("fields", "user(displayName,emailAddress,photoLink)")
            .call()?
            .into_json()?;
        let email = v["user"]["emailAddress"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Нет адреса Google")?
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
        "Эти заметки связаны с другим аккаунтом"
    );
    let refresh = tokens["refresh_token"]
        .as_str()
        .context("Нет разрешения на фоновый обмен")?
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
    let mut s = decode_session(&fs::read(path).context("Не удалось прочитать сеанс Google")?)?;
    ensure!(book.owner.as_ref() == Some(&s.email), "Войдите снова");
    let response = http()
        .post(TOKEN)
        .send_form(&[
            ("client_id", &s.client.client_id),
            ("client_secret", &s.client.client_secret),
            ("refresh_token", &s.refresh),
            ("grant_type", "refresh_token"),
        ])
        .map_err(|error| match error {
            ureq::Error::Status(400, response) if response.status() == 400 => {
                if response
                    .into_json::<Value>()
                    .ok()
                    .is_some_and(|v| v["error"] == "invalid_grant")
                {
                    anyhow::Error::new(Reconnect)
                } else {
                    anyhow::anyhow!("Google отклонил запрос обновления сеанса")
                }
            }
            e => e.into(),
        })?;
    let tokens: Value = response.into_json()?;
    let drive = Google::new(&tokens)?;
    if let Some(next) = tokens["refresh_token"]
        .as_str()
        .filter(|v| !v.is_empty() && *v != s.refresh)
    {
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
            #[serde(default)]
            files: Vec<File>,
            next_page_token: Option<String>,
            incomplete_search: Option<bool>,
        }
        let mut out = BTreeMap::<String, Remote>::new();
        let mut next = None::<String>;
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
                req = req.query("pageToken", &p)
            }
            let page: Page = serde_json::from_reader(BufReader::new(
                req.call().map_err(drive_error)?.into_reader(),
            ))?;
            ensure!(
                page.incomplete_search != Some(true),
                "Drive вернул неполный список"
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
                    job.join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("Загрузка прервана")))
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
            .context("Некорректный формат заметки")?;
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
                .call()?;
            if let Some(tag) = current.header("ETag") {
                request = request.set("If-Match", tag);
            }
            let props: Value = current.into_json()?;
            ensure!(
                props["appProperties"]["changed"] == r.changed.to_string()
                    && (props["appProperties"]["deleted"] == "1") == r.deleted,
                "Заметка в Drive изменилась. Повторите обмен."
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
            bail!("Drive не подтвердил запись")
        }
        Ok(())
    }
}

fn drive_error(err: ureq::Error) -> anyhow::Error {
    match err {
        ureq::Error::Status(status, response) => {
            let reason = response
                .into_json::<Value>()
                .ok()
                .and_then(|v| {
                    v["error"]["errors"][0]["reason"]
                        .as_str()
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            let hint = match status {
                401 => "Войдите в Google повторно",
                403 => "Проверьте разрешение Cotes на доступ к Google Drive",
                404 | 412 => "Файл изменился, повторите синхронизацию",
                429 | 500..=599 => "Google Drive временно недоступен",
                _ => "Запрос к Google Drive отклонён",
            };
            anyhow::anyhow!("{hint} (HTTP {status} {reason})")
        }
        ureq::Error::Transport(t) => anyhow::anyhow!("Ошибка сети Google Drive: {:?}", t.kind()),
    }
}
