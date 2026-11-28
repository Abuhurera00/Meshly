//! Pluggable networking: which addresses to listen on and how displays reach
//! the runtime.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::process::Command;

use anyhow::{bail, Context, Result};
use meshly_core::Network;

/// Addresses to bind for a network mode.
pub fn bind_addresses(network: &Network, port: u16) -> Result<Vec<SocketAddr>> {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    Ok(match network {
        Network::Local => vec![loopback],
        Network::Lan => vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)],
        Network::Tailscale => {
            let ip = tailscale_ip().context(
                "Tailscale mode needs the `tailscale` command and a running, logged-in Tailscale",
            )?;
            vec![loopback, SocketAddr::new(ip, port)]
        }
        Network::Custom(addr) => {
            let ip: IpAddr = addr
                .parse()
                .with_context(|| format!("{addr:?} is not an IP address"))?;
            if ip.is_loopback() {
                vec![SocketAddr::new(ip, port)]
            } else {
                vec![loopback, SocketAddr::new(ip, port)]
            }
        }
    })
}

/// URLs displays can use, best first.
pub fn public_urls(network: &Network, binds: &[SocketAddr], port: u16) -> Vec<String> {
    let mut urls = Vec::new();
    match network {
        Network::Local => {}
        Network::Lan => {
            if let Some(ip) = lan_ip() {
                urls.push(format!("http://{ip}:{port}"));
            }
        }
        Network::Tailscale => {
            if let Some(name) = tailscale_dns_name() {
                urls.push(format!("http://{name}:{port}"));
            }
            for b in binds.iter().filter(|b| !b.ip().is_loopback()) {
                urls.push(format!("http://{}", b));
            }
        }
        Network::Custom(_) => {
            for b in binds.iter().filter(|b| !b.ip().is_loopback()) {
                urls.push(format!("http://{}", b));
            }
        }
    }
    urls.push(format!("http://localhost:{port}"));
    urls
}

/// The address this machine would use to reach the internet. No packets are
/// sent; connecting a UDP socket only consults the routing table.
pub fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?; // TEST-NET-1, never routed
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

pub fn tailscale_ip() -> Result<IpAddr> {
    let out = Command::new("tailscale").args(["ip", "-4"]).output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or("").trim();
    Ok(first.parse()?)
}

fn tailscale_dns_name() -> Option<String> {
    let out = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let name = v
        .get("Self")?
        .get("DNSName")?
        .as_str()?
        .trim_end_matches('.');
    (!name.is_empty()).then(|| name.to_string())
}

/// HTTPS URLs for a certificate host (if any) and the bound addresses.
pub fn https_urls(host: Option<&str>, binds: &[SocketAddr], port: u16) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(h) = host {
        urls.push(format!("https://{h}:{port}"));
    }
    for b in binds.iter().filter(|b| !b.ip().is_loopback()) {
        if b.ip().is_unspecified() {
            if let Some(ip) = lan_ip() {
                urls.push(format!("https://{ip}:{port}"));
            }
        } else {
            urls.push(format!("https://{}:{port}", b.ip()));
        }
    }
    urls.push(format!("https://localhost:{port}"));
    urls
}

/// This machine's MagicDNS name, e.g. `studio.tail1234.ts.net`.
pub fn tailscale_host() -> Option<String> {
    tailscale_dns_name()
}

/// Obtain or renew a Let's Encrypt certificate through Tailscale.
/// Needs MagicDNS and HTTPS certificates enabled for the tailnet.
pub fn tailscale_cert(host: &str, cert: &std::path::Path, key: &std::path::Path) -> Result<()> {
    if let Some(dir) = cert.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = Command::new("tailscale")
        .arg("cert")
        .arg("--cert-file")
        .arg(cert)
        .arg("--key-file")
        .arg(key)
        .arg(host)
        .output()
        .context("running `tailscale cert`")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}
