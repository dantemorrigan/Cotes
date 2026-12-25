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
