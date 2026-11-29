use anyhow::{Context, Result, anyhow, ensure};
use schannel::{
    cert_context::ValidUses,
    cert_store::{CertStore, CertStoreBuilder},
};
use std::{
    collections::HashSet,
    io::{self, Write},
    sync::{Arc, Mutex, OnceLock, Weak},
};
use tempfile::NamedTempFile;

const SERVER_AUTH: &str = "1.3.6.1.5.5.7.3.1";
const CRYPT_E_NOT_FOUND: i32 = 0x80092004_u32 as i32;

/// Supply the current user's Windows trust anchors to an app-managed Git child.
/// The returned lease keeps the PEM available until the child has exited.
pub(crate) fn native_roots() -> Result<Arc<NamedTempFile>> {
    static PEM: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    static ACTIVE_BUNDLE: Mutex<Weak<NamedTempFile>> = Mutex::new(Weak::new());

    let pem = PEM
        .get_or_init(|| root_pem().map_err(|error| format!("{error:#}")))
        .as_ref()
        .map_err(|error| anyhow!(error.clone()))?;
    let mut active = ACTIVE_BUNDLE.lock().unwrap();
    if let Some(bundle) = active.upgrade() {
        return Ok(bundle);
    }
    let mut bundle = tempfile::Builder::new()
        .prefix("squirrel-windows-roots-")
        .suffix(".pem")
        .tempfile()
        .context("Could not create a temporary Windows CA bundle")?;
    bundle
        .write_all(pem)
        .and_then(|()| bundle.flush())
        .context("Could not write the Windows CA bundle")?;
    let bundle = Arc::new(bundle);
    *active = Arc::downgrade(&bundle);
    Ok(bundle)
}

fn root_pem() -> Result<Vec<u8>> {
    let mut store = CertStoreBuilder::new();
    store.read_only();
    // The logical CurrentUser ROOT includes the inherited LocalMachine roots.
    let roots = store
        .open_current_user("ROOT")
        .context("Could not read the Windows trusted root certificate store")?;

    let mut excluded = HashSet::new();
    collect_disallowed(store.open_current_user("Disallowed"), &mut excluded)
        .context("Could not read the current user's Windows disallowed certificates")?;
    collect_disallowed(store.open_local_machine("Disallowed"), &mut excluded)
        .context("Could not read the machine's Windows disallowed certificates")?;

    let mut pem = Vec::new();
    for cert in roots.certs() {
        let valid_for_server = match cert.valid_uses() {
            Ok(ValidUses::All) => true,
            Ok(ValidUses::Oids(oids)) => oids.iter().any(|oid| oid == SERVER_AUTH),
            Err(_) => false,
        };
        if !matches!(cert.is_time_valid(), Ok(true))
            || !valid_for_server
            || !excluded.insert(cert.to_der().to_vec())
        {
            continue;
        }
        let entry = cert
            .to_pem()
            .context("Could not encode a Windows root certificate")?;
        pem.extend_from_slice(entry.trim_end().as_bytes());
        pem.push(b'\n');
    }
    ensure!(
        !pem.is_empty(),
        "No valid Windows HTTPS root certificates found"
    );
    Ok(pem)
}

fn collect_disallowed(
    store: io::Result<CertStore>,
    excluded: &mut HashSet<Vec<u8>>,
) -> io::Result<()> {
    match store {
        Ok(store) => excluded.extend(store.certs().map(|cert| cert.to_der().to_vec())),
        Err(error)
            if error.kind() == io::ErrorKind::NotFound
                || error.raw_os_error() == Some(CRYPT_E_NOT_FOUND) => {}
        Err(error) => return Err(error),
    }
    Ok(())
}
