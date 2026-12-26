use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::io::{self, Write};

pub enum Outcome {
    Success,
    Cancelled,
    Error,
}

impl Outcome {
    pub fn respond(self, mut socket: impl Write) -> io::Result<()> {
        // Only fixed text goes into the browser. All account and error details
        // stay in the app. Clear the temporary OAuth query from browser history.
        let (status, symbol, heading, message) = match self {
            Self::Success => (
                "success",
                "M5 12l5 5L20 7",
                tr!("Вы вошли в Cotes", "Signed in to Cotes"),
                tr!(
                    "Вернитесь к заметкам в приложении. Эту вкладку можно закрыть.",
                    "Return to your notes in Cotes. You can close this tab."
                ),
            ),
            Self::Cancelled => (
                "cancel",
                "M6 6l12 12M18 6L6 18",
                tr!("Вход отменён", "Sign-in cancelled"),
                tr!(
                    "Чтобы выбрать аккаунт, вернитесь в Cotes и начните вход заново.",
                    "Return to Cotes and start sign-in again to choose an account."
                ),
            ),
            Self::Error => (
                "error",
                "M12 5v9M12 19v.1",
                tr!("Не удалось войти", "Could not sign in"),
                tr!(
                    "Вернитесь в Cotes. В настройках Google Drive можно проверить причину и повторить вход.",
                    "Return to Cotes. Open Google Drive settings to see what happened and try again."
                ),
            ),
        };
        let script = "history.replaceState(null, '', location.pathname)";
        let hash = STANDARD.encode(Sha256::digest(script));
        let body = include_str!("../assets/sign-in.html")
            .replace("{{lang}}", tr!("ru", "en"))
            .replace("{{signin}}", tr!("Вход через Google", "Google sign-in"))
            .replace("{{close}}", tr!("Закрыть вкладку", "Close tab"))
            .replace("{{script}}", script)
            .replace("{{status}}", status)
            .replace("{{symbol}}", symbol)
            .replace("{{heading}}", heading)
            .replace("{{message}}", message)
            .replace(
                "{{cat}}",
                &STANDARD.encode(include_bytes!("../assets/Cotes.png")),
            )
            .replace(
                "{{google}}",
                &STANDARD.encode(include_bytes!("../assets/google-g.png")),
            );
        write!(
            socket,
            "HTTP/1.1 200 OK\r\n\
            Content-Type: text/html; charset=utf-8\r\n\
            Cache-Control: no-store\r\n\
            Referrer-Policy: no-referrer\r\n\
            Content-Security-Policy: default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'sha256-{hash}'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\
            Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        socket.write_all(body.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_pages_are_private_and_clear_query() -> io::Result<()> {
        for outcome in [Outcome::Success, Outcome::Cancelled, Outcome::Error] {
            let mut bytes = Vec::new();
            outcome.respond(&mut bytes)?;
            let response = String::from_utf8(bytes).unwrap();
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(headers.contains("Cache-Control: no-store"));
            assert!(headers.contains("Referrer-Policy: no-referrer"));
            assert!(headers.contains("default-src 'none'"));
            assert!(headers.contains("frame-ancestors 'none'"));
            assert!(headers.contains(&format!("Content-Length: {}", body.len())));
            assert!(body.contains("history.replaceState(null, '', location.pathname)"));
            assert!(!body.contains("location.search"));
        }
        Ok(())
    }
}
