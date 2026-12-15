use crate::settings::valid_code;
use axum::http::{
    HeaderMap,
    header::{HOST, ORIGIN},
    uri::Authority,
};
use instruments_remote_protocol::normalize_pairing_code;
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, Write},
    net::IpAddr,
    path::Path,
    time::{Duration, Instant},
};
pub fn is_local_network_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback() || v.is_unique_local() || v.is_unicast_link_local(),
    }
}
pub(super) fn valid_origin(h: &HeaderMap) -> bool {
    if !h.contains_key(ORIGIN) {
        return true;
    }
    fn one(h: &HeaderMap, k: axum::http::HeaderName) -> Option<&str> {
        let mut values = h.get_all(k).iter();
        let v = values.next()?.to_str().ok()?;
        values.next().is_none().then_some(v)
    }
    let (Some(origin), Some(host)) = (one(h, ORIGIN), one(h, HOST)) else {
        return false;
    };
    let Some((scheme, raw)) = origin.split_once("://") else {
        return false;
    };
    let default = match scheme {
        "https" => 443,
        "http" => 80,
        _ => return false,
    };
    let parse = |s: &str| {
        s.parse::<Authority>().ok().filter(|a| {
            let host = a.host();
            let valid_host =
                if let Some(ip) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
                    ip.parse::<std::net::Ipv6Addr>().is_ok()
                } else {
                    !host.is_empty()
                        && host
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
                };
            valid_host && !s.contains('@') && (s == host || a.port_u16().is_some())
        })
    };
    let (Some(a), Some(b)) = (parse(raw), parse(host)) else {
        return false;
    };
    a.host().eq_ignore_ascii_case(b.host())
        && a.port_u16().unwrap_or(default) == b.port_u16().unwrap_or(default)
}
pub fn generate_pairing_code() -> io::Result<String> {
    loop {
        let mut bytes = [0; 4];
        getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
        let n = u32::from_le_bytes(bytes);
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}
pub fn load_or_create_pairing_code(
    explicit: Option<&str>,
    path: Option<&Path>,
) -> io::Result<String> {
    if let Some(code) = explicit {
        return if valid_code(code) {
            Ok(normalize_pairing_code(code))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid pairing code",
            ))
        };
    }
    let Some(path) = path else {
        return generate_pairing_code();
    };
    if let Ok(raw) = fs::read_to_string(path)
        && valid_code(raw.trim())
    {
        return Ok(normalize_pairing_code(&raw));
    }
    let code = generate_pairing_code()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut suffix = [0; 8];
    getrandom::fill(&mut suffix).map_err(|e| io::Error::other(e.to_string()))?;
    let tmp = path.with_extension(format!("{:016x}.tmp", u64::from_le_bytes(suffix)));
    let mut file = options.open(&tmp)?;
    let result = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        writeln!(file, "{code}")?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(tmp);
        return Err(error);
    }
    Ok(code)
}
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()).max(32) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    std::hint::black_box(diff) == 0
}
#[derive(PartialEq, Eq, Debug)]
pub(super) enum AuthOutcome {
    Ok,
    Wrong,
    RateLimited,
}

#[derive(Default)]
pub(super) struct Attempts(HashMap<IpAddr, VecDeque<Instant>>);
impl Attempts {
    pub fn verify(&mut self, peer: IpAddr, code: &str, guess: &str) -> AuthOutcome {
        let peer = peer.to_canonical();
        let now = Instant::now();
        self.0.retain(|_, times| {
            times.retain(|t| now.duration_since(*t) < Duration::from_secs(30));
            !times.is_empty()
        });
        if self.0.get(&peer).is_some_and(|times| times.len() >= 5) {
            return AuthOutcome::RateLimited;
        }
        if constant_time_eq(code.as_bytes(), normalize_pairing_code(guess).as_bytes()) {
            return AuthOutcome::Ok;
        }
        if self.0.len() >= 256
            && !self.0.contains_key(&peer)
            && let Some((&oldest, _)) = self.0.iter().min_by_key(|(_, times)| times.back().copied())
        {
            self.0.remove(&oldest);
        }
        self.0.entry(peer).or_default().push_back(now);
        AuthOutcome::Wrong
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attempts_expire_and_evict_the_least_recent_peer() {
        let mut attempts = Attempts::default();
        for n in 0..=255 {
            attempts.verify([192, 168, 1, n].into(), "123456", "wrong");
        }
        let oldest = IpAddr::from([192, 168, 1, 7]);
        attempts.0.get_mut(&oldest).unwrap()[0] = Instant::now() - Duration::from_secs(10);
        attempts.verify([192, 168, 2, 1].into(), "123456", "wrong");
        assert_eq!(attempts.0.len(), 256);
        assert!(!attempts.0.contains_key(&oldest));
        let peer = IpAddr::from([192, 168, 1, 8]);
        attempts.0.insert(
            peer,
            VecDeque::from([Instant::now() - Duration::from_secs(31); 5]),
        );
        assert_eq!(attempts.verify(peer, "123456", "123456"), AuthOutcome::Ok);
        assert!(!attempts.0.contains_key(&peer));
    }

    #[test]
    fn origin_is_a_single_matching_authority() {
        let mut h = HeaderMap::new();
        h.insert(HOST, "[::1]:8080".parse().unwrap());
        h.insert(ORIGIN, "http://[::1]:8080".parse().unwrap());
        assert!(valid_origin(&h));
        h.remove(ORIGIN);
        h.insert(HOST, "PI.local:80".parse().unwrap());
        assert!(valid_origin(&h));
        for origin in ["http://pi.local", "http://PI.LOCAL:80"] {
            h.insert(ORIGIN, origin.parse().unwrap());
            assert!(valid_origin(&h));
        }
        for origin in [
            "null",
            "https://pi.local",
            "http://pi.local:bad",
            "http://user@pi.local",
            "http://evil/PI.local",
            "http://pi.local?other",
            "http://pi.local.evil",
            "file://pi.local",
        ] {
            h.insert(ORIGIN, origin.parse().unwrap());
            assert!(!valid_origin(&h), "{origin}");
        }
        h.insert(ORIGIN, "http://pi.local".parse().unwrap());
        h.append(ORIGIN, "http://pi.local".parse().unwrap());
        assert!(!valid_origin(&h));
    }
}
