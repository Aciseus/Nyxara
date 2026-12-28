//! Reading from the internet. Every request names the addresses it may end up at, also after a redirect.

use nyxara_core::error::{anyhow, bail, Result};
use std::fmt;
use std::io::Read;
use std::sync::LazyLock;
use std::time::Duration;
use ureq::ResponseExt;
pub use url::Url;

/// A site answered, but not with what was asked for.
#[derive(Debug)]
pub struct Refused {
    pub code: u16,
    pub host: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{} answered {}", self.host, self.code)
    }
}

impl std::error::Error for Refused {}

/// The number a site answered with, if it is that what went wrong.
pub fn refused(error: &nyxara_core::error::Error) -> Option<u16> {
    error.downcast_ref::<Refused>().map(|refused| refused.code)
}

pub struct Reply {
    pub url: Url,
    pub size: u64,
    body: ureq::BodyReader<'static>,
}

impl Read for Reply {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.body.read(buffer)
    }
}

impl Reply {
    /// All of it, or nothing when it is larger than `most`.
    pub fn all(self, most: u64) -> Result<Vec<u8>> {
        let (host, mut data) = (self.url.host_str().unwrap_or("").to_string(), Vec::new());
        self.body.take(most + 1).read_to_end(&mut data).map_err(|_| anyhow!("The connection to {host} was cut off. Try again."))?;
        if data.len() as u64 > most {
            bail!("The reply from {host} was too large.");
        }
        Ok(data)
    }
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).https_only(true).max_redirects(8).build().into()
});

pub struct Ask<'a> {
    pub agent: &'a str,
    pub accept: &'a str,
    /// How long a site may stay silent.
    pub patience: Duration,
    pub allowed: &'a dyn Fn(&Url) -> bool,
}

/// Open an address. `allowed` has to say yes to it, and to where it leads.
pub fn open(address: &str, ask: Ask) -> Result<Reply> {
    let url = Url::parse(address)?;
    if url.scheme() != "https" || !(ask.allowed)(&url) {
        bail!("Refusing to read {address}");
    }
    let host = url.host_str().unwrap_or("").to_string();
    if cfg!(test) {
        bail!("{host} could not be reached (a test).");
    }
    let request = AGENT.get(address).header("User-Agent", ask.agent).header("Accept", ask.accept).config()
        .timeout_connect(Some(ask.patience)).timeout_recv_response(Some(ask.patience)).build();
    let reply = request.call().map_err(|error| anyhow!("{host} could not be reached ({error}).", ))?;
    let end = Url::parse(&reply.get_uri().to_string())?;
    if end.scheme() != "https" || !(ask.allowed)(&end) {
        bail!("{host} sent Nyxara to another website.");
    }
    if !reply.status().is_success() {
        return Err(Refused { code: reply.status().as_u16(), host }.into());
    }
    let body = reply.into_body();
    Ok(Reply { url: end, size: body.content_length().unwrap_or(0), body: body.into_reader() })
}
