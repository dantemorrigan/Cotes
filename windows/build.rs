use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=google-client.json");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("desktop.json");
    let raw = match fs::read("google-client.json") {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::write(output, b"").unwrap();
            return;
        }
        Err(e) => panic!("Cannot read Desktop OAuth configuration: {e}"),
    };
    let config: serde_json::Value =
        serde_json::from_slice(&raw).expect("Invalid Google Desktop JSON");
    let installed = &config["installed"];
    let id = installed["client_id"]
        .as_str()
        .filter(|v| v.ends_with(".apps.googleusercontent.com"))
        .expect("Expected Desktop app client_id");
    let secret = installed["client_secret"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .expect("Missing Desktop client_secret");
    // Installed clients are public. Never include web clients or service account keys.
    let data = serde_json::json!({"installed":{"client_id":id,"client_secret":secret}});
    fs::write(output, data.to_string()).unwrap();
}
