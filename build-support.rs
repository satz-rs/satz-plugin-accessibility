//! Development compile-time source binding; never linked into runtime libraries.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

pub const SOURCE_DOMAIN: &str = "satz-accessibility-guest-source-v1";

pub fn bind() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"),
    );
    let inputs = satz_wit::sources::read(&manifest).expect("declared guest build inputs");
    let inventory: Vec<_> = inputs
        .iter()
        .map(|(name, bytes)| {
            println!("cargo:rerun-if-changed={name}");
            json!({"path":name,"size":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))})
        })
        .collect();
    let source = serde_json::to_vec(&inventory).expect("serialize JSON");
    let binding = format!(
        "{:x}",
        Sha256::digest([SOURCE_DOMAIN.as_bytes(), b"\0", &source].concat())
    );
    let catalogue: Value =
        serde_json::from_slice(&std::fs::read(manifest.join("catalogue.json")).expect("read file"))
            .expect("catalogue.json is JSON");
    let meta = json!({"target":std::env::var("TARGET").expect("Cargo sets TARGET"),"source_binding":binding,"source_inventory":inventory,"source_domain":SOURCE_DOMAIN,"toolchain":"rustc 1.99.1","catalogue_version":catalogue["version"]});
    satz_wit::build::Plugin::builder(env!("CARGO_PKG_NAME"))
        .check_site()
        .named("check_accessibility")
        .settings()
        .metadata(&meta)
        .build()
        .expect("valid plugin declaration");
}
