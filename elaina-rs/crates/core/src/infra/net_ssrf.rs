//! Shared SSRF-safe URL, IP, DNS-pinning, and HTTP client helpers used across
//! `infra::sandbox_protocol` and `service::performance::asset_updater`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use reqwest::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SsrfValidationError {
    BadUrl(String),
    ForbiddenScheme(String),
    ForbiddenHost(String),
    ForbiddenIp(String),
    DnsFailure(String),
}

impl std::fmt::Display for SsrfValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUrl(m) => write!(f, "Invalid proxy URL: {m}"),
            Self::ForbiddenScheme(s) => write!(f, "Blocked non-HTTP(S) scheme: {s}"),
            Self::ForbiddenHost(h) => write!(f, "Blocked forbidden host: {h}"),
            Self::ForbiddenIp(ip) => write!(f, "Blocked non-public IP address: {ip}"),
            Self::DnsFailure(e) => write!(f, "DNS lookup failed: {e}"),
        }
    }
}

impl std::error::Error for SsrfValidationError {}

/// Returns `true` only for globally routable public IPv4 addresses.
/// Rejects RFC 1918, loopback, link-local, broadcast, documentation, unspecified,
/// multicast, `0.0.0.0/8`, Class E (`>= 240.0.0.0/4`), IETF protocol assignments (`192.0.0.0/24`),
/// CGNAT (`100.64.0.0/10`), and RFC 2544 benchmark/TUN Fake-IP (`198.18.0.0/15`).
pub fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64; // 100.64.0.0/10
    let is_benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19); // 198.18.0.0/15
    let is_ietf_protocol = o[0] == 192 && o[1] == 0 && o[2] == 0; // 192.0.0.0/24
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || o[0] == 0
        || o[0] >= 240
        || is_ietf_protocol
        || is_cgnat
        || is_benchmark)
}

/// Returns `true` only for globally routable public IPv4/IPv6 addresses.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_public_ipv4(mapped_v4);
            }
            if v6 == Ipv6Addr::LOCALHOST || v6.is_unspecified() || v6.is_multicast() {
                return false;
            }
            let s = v6.segments();
            let is_unique_local = (s[0] & 0xfe00) == 0xfc00; // fc00::/7
            let is_link_local = (s[0] & 0xffc0) == 0xfe80; // fe80::/10
            let is_site_local = (s[0] & 0xffc0) == 0xfec0; // fec0::/10
            let is_not_global_unicast = (s[0] & 0xe000) != 0x2000; // outside 2000::/3
            let is_ietf_special = s[0] == 0x2001 && s[1] < 0x0200; // 2001::/23 (Teredo/etc.)
            let is_documentation = s[0] == 0x2001 && s[1] == 0x0db8; // 2001:db8::/32
            let is_6to4 = s[0] == 0x2002; // 2002::/16
            !(is_unique_local
                || is_link_local
                || is_site_local
                || is_not_global_unicast
                || is_ietf_special
                || is_documentation
                || is_6to4)
        }
    }
}

/// Returns `true` for RFC 2544 / Clash & Mihomo TUN Fake-IP (`198.18.0.0/15`).
pub fn is_tun_fake_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 198 && (o[1] == 18 || o[1] == 19)
}

/// Allows public IPs plus RFC 2544 TUN Fake-IP (`198.18.0.0/15`, including IPv4-mapped IPv6)
/// only for DNS-resolved public hostnames, while continuing to reject all loopback, RFC 1918,
/// link-local, CGNAT, and private IPv6 ranges.
pub fn is_allowed_dns_resolved_ip(ip: IpAddr) -> bool {
    if is_public_ip(ip) {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => is_tun_fake_ipv4(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(is_tun_fake_ipv4),
    }
}

/// Returns `true` if an explicit HTTP/HTTPS/ALL proxy environment variable is set.
pub fn has_explicit_env_proxy() -> bool {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .any(|key| std::env::var(key).is_ok_and(|v| !v.trim().is_empty()))
}

/// Checks whether a normalized lowercase host name (without trailing dot) is local/internal.
pub fn is_forbidden_hostname(host_lower: &str) -> bool {
    host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
}

/// Validates syntax, scheme (`http`/`https` only), absence of embedded credentials,
/// hostname allowlist rules, and literal IP checks.
pub fn validate_public_http_url(raw_url: &str) -> Result<Url, SsrfValidationError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err(SsrfValidationError::BadUrl("empty url".into()));
    }
    let parsed = Url::parse(trimmed).map_err(|e| SsrfValidationError::BadUrl(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(SsrfValidationError::ForbiddenScheme(other.to_string())),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(SsrfValidationError::BadUrl(
            "embedded credentials disallowed".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| SsrfValidationError::BadUrl("missing host".into()))?;
    let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
    if is_forbidden_hostname(&host_lower) {
        return Err(SsrfValidationError::ForbiddenHost(host_lower));
    }
    let stripped_v6 = host_lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = stripped_v6.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(SsrfValidationError::ForbiddenIp(ip.to_string()));
        }
    }
    Ok(parsed)
}

/// Validates a redirect `Location` target against the same static SSRF policy.
pub fn resolve_redirect_url(current: &Url, location: &str) -> Result<Url, SsrfValidationError> {
    let joined = current
        .join(location.trim())
        .map_err(|e| SsrfValidationError::BadUrl(e.to_string()))?;
    validate_public_http_url(joined.as_str())
}

/// Performs connect-time DNS resolution and verifies every resolved IP is allowed
/// (defeating DNS rebinding while permitting Clash/Mihomo TUN Fake-IPs for resolved domains).
pub async fn resolve_and_validate_host_addrs(
    url: &Url,
    timeout: Option<Duration>,
) -> Result<(String, Vec<SocketAddr>), SsrfValidationError> {
    let raw_host = url
        .host_str()
        .ok_or_else(|| SsrfValidationError::BadUrl("missing host".into()))?;
    let host = raw_host.trim_start_matches('[').trim_end_matches(']');
    let port = url
        .port_or_known_default()
        .ok_or_else(|| SsrfValidationError::BadUrl("unknown port".into()))?;

    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(SsrfValidationError::ForbiddenIp(ip.to_string()));
        }
        return Ok((host.to_string(), vec![SocketAddr::new(ip, port)]));
    }

    let lookup_fut = tokio::net::lookup_host((host, port));
    let resolved = match timeout {
        Some(limit) => tokio::time::timeout(limit, lookup_fut)
            .await
            .map_err(|_| SsrfValidationError::DnsFailure(format!("DNS lookup timed out for {host}")))?
            .map_err(|e| SsrfValidationError::DnsFailure(e.to_string()))?,
        None => lookup_fut
            .await
            .map_err(|e| SsrfValidationError::DnsFailure(e.to_string()))?,
    };
    let addrs: Vec<SocketAddr> = resolved.collect();
    if addrs.is_empty() {
        return Err(SsrfValidationError::DnsFailure(
            "no records returned".into(),
        ));
    }
    for addr in &addrs {
        if !is_allowed_dns_resolved_ip(addr.ip()) {
            return Err(SsrfValidationError::ForbiddenIp(addr.ip().to_string()));
        }
    }
    Ok((host.to_string(), addrs))
}

/// Builds a DNS-pinned, non-redirecting, `.no_proxy()` HTTP client bound to validated addresses.
pub fn build_pinned_http_client(
    host: &str,
    addrs: &[SocketAddr],
    connect_timeout: Duration,
    timeout: Duration,
) -> std::result::Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, addrs)
        .build()
}

/// Custom DNS resolver enforcing strict SSRF/DNS-rebinding IP checks inside a globally shared
/// HTTP/2 + Keep-Alive `reqwest::Client`.
pub struct SsrfSafeDnsResolver;

impl reqwest::dns::Resolve for SsrfSafeDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
            if is_forbidden_hostname(&host_lower) {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("Proxy blocked forbidden host: {host_lower}"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let stripped_v6 = host_lower.trim_start_matches('[').trim_end_matches(']');
            if let Ok(ip) = stripped_v6.parse::<IpAddr>() {
                if !is_public_ip(ip) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("Proxy blocked non-public literal IP: {ip}"),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
            }
            let addrs = tokio::net::lookup_host((host.as_str(), 0)).await?;
            let mut allowed: Vec<SocketAddr> = Vec::new();
            for addr in addrs {
                if !is_allowed_dns_resolved_ip(addr.ip()) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("Proxy blocked private/reserved IP: {}", addr.ip()),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
                allowed.push(addr);
            }
            if allowed.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("Proxy DNS returned no addresses for {host}"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let iter: reqwest::dns::Addrs = Box::new(allowed.into_iter());
            Ok(iter)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_url_guard_rejects_private_reserved_credentials_and_tun_fake_ip() {
        let blocked = [
            "",
            "file:///etc/passwd",
            "ftp://example.com/a",
            "http://localhost/secret",
            "http://sub.localhost/a",
            "http://router.local/",
            "http://meta.internal/",
            "http://127.0.0.1:8080/x",
            "http://10.0.0.1/x",
            "http://172.16.0.1/x",
            "http://192.168.1.1/x",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/cgnat",
            "http://198.18.0.1/tun-fake-literal",
            "http://192.0.0.1/ietf",
            "http://240.0.0.1/class-e",
            "http://[::1]/loopback",
            "http://[::ffff:127.0.0.1]/v4mapped",
            "http://[fc00::1]/ula",
            "http://[fe80::1]/link-local",
            "http://[2001:db8::1]/doc",
            "http://user:pass@example.com/update.json",
            "https://token@example.com/update.json",
        ];
        for raw in blocked {
            assert!(
                validate_public_http_url(raw).is_err(),
                "expected net_ssrf to reject {raw}"
            );
        }

        assert!(validate_public_http_url("https://example.com/manifest.json").is_ok());
        assert!(validate_public_http_url("https://93.184.216.34/file.png").is_ok());
        assert!(validate_public_http_url("https://[2606:2800:220:1:248:1893:25c8:1946]/").is_ok());
    }

    #[test]
    fn dns_resolved_ip_policy_allows_clash_tun_fake_ip_but_rejects_private_ranges() {
        let fake_v4: IpAddr = "198.18.0.42".parse().unwrap();
        let fake_v6_mapped: IpAddr = "::ffff:198.19.1.5".parse().unwrap();
        assert!(!is_public_ip(fake_v4));
        assert!(!is_public_ip(fake_v6_mapped));
        assert!(is_allowed_dns_resolved_ip(fake_v4));
        assert!(is_allowed_dns_resolved_ip(fake_v6_mapped));

        assert!(!is_allowed_dns_resolved_ip("127.0.0.1".parse().unwrap()));
        assert!(!is_allowed_dns_resolved_ip("10.0.0.1".parse().unwrap()));
        assert!(!is_allowed_dns_resolved_ip("100.64.0.1".parse().unwrap()));
        assert!(!is_allowed_dns_resolved_ip("169.254.169.254".parse().unwrap()));
        assert!(!is_allowed_dns_resolved_ip("fc00::1".parse().unwrap()));
        assert!(is_allowed_dns_resolved_ip("93.184.216.34".parse().unwrap()));
    }

    #[test]
    fn redirect_validation_blocks_ssrf_hops_and_allows_relative_public_paths() {
        let origin = Url::parse("https://example.com/v1/manifest.json").unwrap();
        assert!(resolve_redirect_url(&origin, "http://127.0.0.1/secret").is_err());
        assert!(resolve_redirect_url(&origin, "http://user:pw@example.com/a").is_err());
        assert!(resolve_redirect_url(&origin, "file:///etc/hosts").is_err());
        assert_eq!(
            resolve_redirect_url(&origin, "/v2/manifest.json")
                .unwrap()
                .as_str(),
            "https://example.com/v2/manifest.json"
        );
    }

    #[test]
    fn pinned_client_builds_for_validated_public_addrs() {
        let addrs = [SocketAddr::new(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)), 443)];
        assert!(build_pinned_http_client(
            "example.com",
            &addrs,
            Duration::from_secs(10),
            Duration::from_secs(30),
        )
        .is_ok());
    }
}
