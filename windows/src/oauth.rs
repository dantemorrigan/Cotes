//! Desktop authorization parameters and the one-use IPv4 loopback callback.
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::{
    collections::BTreeMap,
    io::Read,
    net::TcpStream,
    time::{Duration, Instant},
};
use url::Url;
use zeroize::Zeroizing;

const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";

pub struct Attempt {
    pub redirect: String,
    pub verifier: Zeroizing<String>,
    state: String,
    host: String,
}

fn random() -> Result<String> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    getrandom::fill(bytes.as_mut()).map_err(|_| {
        anyhow::anyhow!(tr!(
            "Нет системного источника случайных данных",
            "System random number generator unavailable"
        ))
    })?;
    Ok(URL_SAFE_NO_PAD.encode(bytes.as_slice()))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub enum Callback {
    Code(Zeroizing<String>),
    Cancelled,
    Denied,
}

impl Attempt {
    pub fn new(port: u16) -> Result<Self> {
        let host = format!("127.0.0.1:{port}");
        Ok(Self {
            redirect: format!("http://{host}/"),
            host,
            verifier: Zeroizing::new(random()?),
            state: random()?,
        })
    }

    pub fn authorization(&self, client_id: &str) -> Result<Url> {
        let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", client_id),
            ("redirect_uri", &self.redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("state", &self.state),
            ("access_type", "offline"),
            ("prompt", "select_account consent"),
            ("code_challenge", &challenge(&self.verifier)),
            ("code_challenge_method", "S256"),
        ]);
        Ok(url)
    }

    pub fn receive(&self, mut socket: &TcpStream, deadline: Instant) -> Option<Callback> {
        if !socket.peer_addr().ok()?.ip().is_loopback() {
            return None;
        }
        socket.set_nonblocking(false).ok()?;
        // An idle preconnection must not hold the callback listener indefinitely.
        let end = deadline.min(Instant::now() + Duration::from_secs(3));
        let mut data = Zeroizing::new([0u8; 16384]);
        let mut size = 0;
        while size < data.len() {
            socket
                .set_read_timeout(Some(end.checked_duration_since(Instant::now())?))
                .ok()?;
            let n = socket.read(&mut data[size..]).ok()?;
            if n == 0 || Instant::now() >= end {
                return None;
            }
            let start = size.saturating_sub(3);
            size += n;
            if data[start..size].windows(4).any(|s| s == b"\r\n\r\n") {
                return self.parse(&data[..size]);
            }
        }
        None
    }

    fn parse(&self, raw: &[u8]) -> Option<Callback> {
        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut req = httparse::Request::new(&mut headers);
        if req.parse(raw).ok()? != httparse::Status::Complete(raw.len())
            || req.method != Some("GET")
            || req.version != Some(1)
        {
            return None;
        }
        let mut hosts = req
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case("Host"));
        if hosts.next()?.value != self.host.as_bytes()
            || hosts.next().is_some()
            || req.headers.iter().any(|h| {
                h.name.eq_ignore_ascii_case("Transfer-Encoding")
                    || (h.name.eq_ignore_ascii_case("Content-Length") && h.value != b"0")
            })
        {
            return None;
        }
        let query = req.path?.strip_prefix("/?")?;
        if query.contains('#') {
            return None;
        }
        let mut args = BTreeMap::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if args.insert(key, value).is_some() {
                return None;
            }
        }
        if args.get("state")?.as_ref() != self.state {
            return None;
        }
        match (args.get("code"), args.get("error")) {
            (Some(code), None)
                if !code.is_empty() && code.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                Some(Callback::Code(Zeroizing::new(code.to_string())))
            }
            (None, Some(e)) if e == "access_denied" => Some(Callback::Cancelled),
            (None, Some(e)) if !e.is_empty() => Some(Callback::Denied),
            _ => None,
        }
    }
}

pub fn validate_grant(v: &serde_json::Value) -> Result<()> {
    // RFC 6749 permits omission when the requested scopes are unchanged.
    if let Some(scope) = v.get("scope") {
        ensure!(
            scope
                .as_str()
                .is_some_and(|s| s.split_ascii_whitespace().eq([SCOPE])),
            tr!(
                "Права Google отличаются от доступа к папке Cotes. Проверьте разрешения аккаунта.",
                "Google granted different permissions. Check access to the Cotes app folder."
            )
        );
    }
    ensure!(
        v["token_type"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("Bearer"))
            && v["access_token"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic())),
        tr!("Некорректный ответ Google", "Invalid response from Google")
    );
    Ok(())
}

#[derive(Debug)]
pub struct Reconnect;
impl std::fmt::Display for Reconnect {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(tr!(
            "Срок доступа истёк. Войдите в Google снова.",
            "Access expired. Sign in to Google again."
        ))
    }
}
impl std::error::Error for Reconnect {}

pub fn http() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(35))
        .redirects(0)
        .build()
}
// Keep URLs, server-supplied text, token bodies and OAuth codes out of UI errors.
pub fn oauth_error(err: ureq::Error) -> anyhow::Error {
    match err {
        ureq::Error::Status(status, _) => anyhow::anyhow!(tf!(
            "Запрос Google отклонён (HTTP {status})",
            "Google rejected the request (HTTP {status})"
        )),
        ureq::Error::Transport(_) => anyhow::anyhow!(tr!(
            "Не удалось связаться с Google",
            "Could not connect to Google"
        )),
    }
}

pub fn token_response(response: ureq::Response) -> Result<Value> {
    ensure!(
        response.status() == 200,
        tr!(
            "Google не подтвердил обмен",
            "Google did not confirm the token exchange"
        )
    );
    let v: Value = serde_json::from_reader(response.into_reader().take(65536)).map_err(|_| {
        anyhow::anyhow!(tr!(
            "Некорректный ответ Google",
            "Invalid response from Google"
        ))
    })?;
    validate_grant(&v)?;
    Ok(v)
}

pub fn refresh_error(path: &Path, error: ureq::Error) -> anyhow::Error {
    match error {
        ureq::Error::Status(400, response) => {
            if response
                .into_json::<Value>()
                .ok()
                .is_some_and(|v| v["error"] == "invalid_grant")
            {
                match crate::session::sign_out(path) {
                    Ok(()) => anyhow::Error::new(Reconnect),
                    Err(_) => anyhow::Error::new(Reconnect).context(tr!(
                        "Доступ истёк. Не удалось очистить сеанс на ПК. Войдите заново.",
                        "Access expired. Could not clear the local session. Sign in again."
                    )),
                }
            } else {
                anyhow::anyhow!(tr!(
                    "Google отклонил запрос обновления сеанса",
                    "Google rejected the session refresh"
                ))
            }
        }
        e => oauth_error(e),
    }
}

#[cfg(windows)]
pub fn revoke_request(refresh: &str) -> Result<()> {
    send_revocation("https://oauth2.googleapis.com/revoke", refresh)
}
fn send_revocation(endpoint: &str, refresh: &str) -> Result<()> {
    let response = http()
        .post(endpoint)
        .send_form(&[("token", refresh)])
        .map_err(oauth_error)?;
    ensure!(
        response.status() == 200,
        tr!(
            "Google не подтвердил отзыв доступа",
            "Google did not confirm that access was revoked"
        )
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::Write, net::TcpListener};

    #[test]
    fn authorization_is_fresh_minimal_and_s256() -> Result<()> {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let a = Attempt::new(54321)?;
        let b = Attempt::new(54321)?;
        assert!(a.state != b.state && a.verifier != b.verifier && a.state != *a.verifier);
        assert_eq!(a.verifier.len(), 43);
        let url = a.authorization("test")?;
        let pairs: BTreeMap<_, _> = url.query_pairs().collect();
        assert_eq!(pairs["scope"], SCOPE);
        assert_eq!(pairs["redirect_uri"], "http://127.0.0.1:54321/");
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert!(pairs["code_challenge"] == challenge(&a.verifier));
        assert!(
            !url.as_str().contains(a.verifier.as_str()) && !pairs.contains_key("client_secret")
        );
        Ok(())
    }

    #[test]
    fn rejects_ambiguous_and_foreign_callbacks() -> Result<()> {
        let mut a = Attempt::new(54321)?;
        a.state = "expected".into();
        let parse = |q: &str| {
            a.parse(format!("GET /?{q} HTTP/1.1\r\nHost: 127.0.0.1:54321\r\n\r\n").as_bytes())
        };
        for q in [
            "code=a",
            "state=bad&code=a",
            "state=expected&code=",
            "state=expected&state=expected&code=a",
            "state=expected&code=a&%63ode=b",
            "state=expected&error=no&code=a",
            "state=expected&code=a%0d",
            "state=expected&code=a#b",
        ] {
            assert!(parse(q).is_none());
        }
        let raw = "GET /?state=expected&code=a HTTP/1.1\r\nHost: 127.0.0.1:54321\r\n\r\n";
        for invalid in [
            raw.replace("GET", "POST"),
            raw.replace("/?", "/other?"),
            raw.replace("54321", "54320"),
            raw.replace("Host:", "X:"),
            raw.replace("Host:", "Host: other\r\nHost:"),
            raw.replace("Host:", "Transfer-Encoding: chunked\r\nHost:"),
            raw.trim_end().to_owned(),
        ] {
            assert!(a.parse(invalid.as_bytes()).is_none());
        }
        assert!(matches!(
            parse("state=expected&error=access_denied"),
            Some(Callback::Cancelled)
        ));
        assert!(matches!(parse("state=expected&code=a%2Fb"),Some(Callback::Code(s)) if *s=="a/b"));
        Ok(())
    }

    #[test]
    fn real_loopback_accepts_only_its_own_attempt() -> Result<()> {
        let l = TcpListener::bind("127.0.0.1:0")?;
        let addr = l.local_addr()?;
        let a = Attempt::new(addr.port())?;
        for valid in [false, true] {
            let mut browser = TcpStream::connect(addr)?;
            let state = if valid { &a.state } else { "wrong" };
            write!(
                browser,
                "GET /?code=fixture&state={state} HTTP/1.1\r\nHost: {addr}\r\n\r\n"
            )?;
            let callback = a.receive(&l.accept()?.0, Instant::now() + Duration::from_secs(2));
            assert_eq!(matches!(callback, Some(Callback::Code(_))), valid);
        }
        Ok(())
    }

    #[test]
    fn grant_must_not_expand_drive_access() {
        let mut v = json!({"access_token":"fixture","token_type":"Bearer"});
        assert!(validate_grant(&v).is_ok());
        v["scope"] = json!(SCOPE);
        assert!(validate_grant(&v).is_ok());
        v["scope"] = json!(format!("{SCOPE} https://www.googleapis.com/auth/drive"));
        assert!(validate_grant(&v).is_err());
        v["scope"] = json!(SCOPE);
        v["access_token"] = json!("bad\r\n");
        assert!(validate_grant(&v).is_err());
    }

    #[test]
    fn only_invalid_grant_clears_session() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("session");
        std::fs::write(&path, b"fixture")?;
        for (status, reason) in [
            (500, "invalid_grant"),
            (400, "invalid_client"),
            (400, "invalid_grant"),
        ] {
            let body = json!({"error":reason,"error_description":"private fixture"}).to_string();
            let response = ureq::Response::new(status, "test", &body)?;
            let error = refresh_error(&path, ureq::Error::Status(status, response));
            let invalid = status == 400 && reason == "invalid_grant";
            assert_eq!(error.is::<Reconnect>(), invalid);
            assert_eq!(std::fs::read(&path)?.is_empty(), invalid);
            assert!(!format!("{error:#}").contains("private fixture"));
        }
        Ok(())
    }

    #[test]
    fn token_response_rejects_redirect_and_malformed_json_without_echoing() -> Result<()> {
        for (status, body) in [(302, "private fixture"), (200, "private fixture")] {
            let result = token_response(ureq::Response::new(status, "test", body)?);
            assert!(result.is_err_and(|e| !format!("{e:#}").contains(body)));
        }
        Ok(())
    }

    #[test]
    fn revocation_posts_in_body_and_never_follows_redirect() -> Result<()> {
        use std::io::{BufRead, BufReader};
        for (status, ok) in [(200, true), (307, false), (400, false)] {
            let l = TcpListener::bind("127.0.0.1:0")?;
            let endpoint = format!("http://{}/revoke", l.local_addr()?);
            let server = std::thread::spawn(move || -> Result<()> {
                let (mut stream, _) = l.accept()?;
                stream.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut r = BufReader::new(&stream);
                let mut line = String::new();
                r.read_line(&mut line)?;
                assert_eq!(line, "POST /revoke HTTP/1.1\r\n");
                loop {
                    line.clear();
                    ensure!(r.read_line(&mut line)? > 0);
                    if line == "\r\n" {
                        break;
                    }
                    assert!(!line.contains("fixture"));
                }
                let mut body = [0u8; 13];
                r.read_exact(&mut body)?;
                assert_eq!(&body, b"token=fixture");
                write!(
                    stream,
                    "HTTP/1.1 {status} Test\r\nLocation: http://127.0.0.1:1/fixture\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )?;
                Ok(())
            });
            let result = send_revocation(&endpoint, "fixture");
            server.join().unwrap()?;
            assert_eq!(result.is_ok(), ok);
            if let Err(e) = result {
                assert!(!format!("{e:#}").contains("fixture"));
            }
        }
        Ok(())
    }
}
