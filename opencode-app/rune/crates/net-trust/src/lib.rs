
#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
pub fn agent_config() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder().tls_config(tls_config())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn agent_config_for(base: &str) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    if base.starts_with("http://") { ureq::Agent::config_builder() } else { agent_config() }
}

#[cfg(target_arch = "wasm32")]
pub fn agent_config() -> ureq_web::Config {
    ureq_web::Agent::config_builder()
}

#[cfg(target_arch = "wasm32")]
pub fn agent_config_for(_base: &str) -> ureq_web::Config {
    ureq_web::Agent::config_builder()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_agent_config() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder().tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::WebPki).build())
}

#[cfg(target_arch = "wasm32")]
pub fn builtin_agent_config() -> ureq_web::Config {
    ureq_web::Agent::config_builder()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_certificate_refusal(e: &ureq::Error) -> bool {
    match e {
        ureq::Error::Rustls(_) => true,
        ureq::Error::Io(io) => io.get_ref().is_some_and(|inner| inner.is::<rustls::Error>()),
        _ => false,
    }
}

#[cfg(target_arch = "wasm32")]
pub fn is_certificate_refusal(_: &ureq_web::Error) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::Specific(roots())).build()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rustls_client_config() -> Option<Arc<rustls::ClientConfig>> {
    static CONFIG: OnceLock<Option<Arc<rustls::ClientConfig>>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut store = rustls::RootCertStore::empty();
            store.add_parsable_certificates(roots().iter().map(|c| rustls::pki_types::CertificateDer::from(c.der()).into_owned()));
            Some(Arc::new(rustls::ClientConfig::builder().with_root_certificates(store).with_no_client_auth()))
        })
        .clone()
}

#[cfg(not(target_arch = "wasm32"))]
fn roots() -> Arc<Vec<ureq::tls::Certificate<'static>>> {
    static ROOTS: OnceLock<Arc<Vec<ureq::tls::Certificate<'static>>>> = OnceLock::new();
    ROOTS
        .get_or_init(|| {
            let builtin = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned());
            let started = std::time::Instant::now();
            let system = rustls_native_certs::load_native_certs().certs;
            eprintln!("net-trust: read {} roots from the system store in {} us", system.len(), started.elapsed().as_micros());
            Arc::new(builtin.chain(system.iter().map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned())).collect())
        })
        .clone()
}