use std::{env, fs, path::PathBuf};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_icon();
        // Rust binaries do not automatically export named statics on Windows.
        if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
            println!("cargo:rustc-link-arg-bin=cotes=/EXPORT:RTSSHooksCompatibility,DATA");
        } else {
            let def = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("cotes.def");
            fs::write(&def, "EXPORTS\n    RTSSHooksCompatibility DATA\n").unwrap();
            println!("cargo:rustc-link-arg-bin=cotes={}", def.display());
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=google-client.json");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let write_client = |id: &str, secret: &str| {
        // These two public desktop parameters remain readable in the binary.
        fs::write(out.join("desktop-id.txt"), id).unwrap();
        fs::write(out.join("desktop-secret.txt"), secret).unwrap();
    };
    let raw = match fs::read("google-client.json") {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            write_client("", "");
            return;
        }
        Err(e) => panic!("Cannot read Desktop OAuth configuration: {e}"),
    };
    let config: serde_json::Value =
        serde_json::from_slice(&raw).expect("Invalid Google Desktop JSON");
    let installed = config["installed"]
        .as_object()
        .expect("Expected installed client");
    assert!(
        config.as_object().is_some_and(|root| root.len() == 1)
            && installed.keys().all(|k| matches!(
                k.as_str(),
                "client_id"
                    | "client_secret"
                    | "project_id"
                    | "auth_uri"
                    | "token_uri"
                    | "auth_provider_x509_cert_url"
                    | "redirect_uris"
            )),
        "Unexpected credentials or fields in Desktop config"
    );
    let id = installed
        .get("client_id")
        .and_then(|v| v.as_str())
        .filter(|v| {
            v.ends_with(".apps.googleusercontent.com")
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        })
        .expect("Expected Desktop app client_id");
    let secret = installed
        .get("client_secret")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && s.len() <= 256 && s.bytes().all(|b| b.is_ascii_graphic()))
        .expect("Expected Desktop client parameter");
    write_client(id, secret);
}

fn embed_icon() {
    use std::process::Command;
    println!("cargo:rerun-if-changed=cotes.rc");
    println!("cargo:rerun-if-changed=assets/Cotes.ico");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(if msvc {
        "cotes.res"
    } else {
        "cotes.o"
    });
    let version = env!("CARGO_PKG_VERSION");
    let rc = output.with_extension("rc");
    let template = fs::read_to_string("cotes.rc").unwrap();
    let source = template
        .replace("COTES_VERSION_TEXT", &format!("\"{version}\""))
        .replace("COTES_VERSION", &format!("{},0", version.replace('.', ",")));
    fs::write(&rc, source).unwrap();
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&output)
            .arg(&rc)
            .status()
    } else {
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        Command::new(tool)
            .args(["-O", "coff", "-I", "."])
            .arg(&rc)
            .arg(&output)
            .status()
    }
    .expect("Install the Windows resource compiler");
    assert!(status.success(), "Windows icon compilation failed");
    println!("cargo:rustc-link-arg={}", output.display());
}
