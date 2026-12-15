//! What the HTTP layer takes from the configuration.

use ipnet::IpNet;
use melodico_core::config::{Config, Subsonic};
use url::Url;

/// The site around the server. The default trusts no proxy, has no home network and skips the
/// default articles.
#[derive(Clone, Debug)]
pub struct Site {
    /// The address users reach melodico at.
    pub public_url: Option<Url>,
    /// Peers whose `X-Forwarded-For` header is believed.
    pub trusted_proxies: Vec<IpNet>,
    /// Networks whose clients are at home.
    pub home_networks: Vec<IpNet>,
    /// The articles that the indexes of the apps skip, separated by spaces.
    pub ignored_articles: String,
}

impl Default for Site {
    fn default() -> Self {
        Site {
            public_url: None,
            trusted_proxies: Vec::new(),
            home_networks: Vec::new(),
            ignored_articles: Subsonic::default().ignored_articles,
        }
    }
}

impl Site {
    /// True when users reach melodico over HTTPS: `public_url` is `https://`. Cookies are `Secure`
    /// then; otherwise they are not, so that signing in works over plain HTTP.
    pub fn secure_context(&self) -> bool {
        self.public_url
            .as_ref()
            .is_some_and(|url| url.scheme() == "https")
    }

    pub fn new(config: &Config) -> Self {
        Site {
            public_url: config.public_url.clone(),
            trusted_proxies: config.trusted_proxies.clone(),
            home_networks: config.home_networks.clone(),
            ignored_articles: config.subsonic.ignored_articles.clone(),
        }
    }
}
