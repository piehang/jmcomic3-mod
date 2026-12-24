//! Automatic proxy detection (Windows registry system proxy + environment variables).

/// Detects the effective proxy URL when the user chooses automatic proxy mode.
///
/// Order:
/// 1. `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` environment variables.
/// 2. On Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`
///    when `ProxyEnable == 1` and `ProxyServer` is non-empty.
pub fn detect_system_proxy() -> Option<String> {
    for key in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        if let Ok(val) = std::env::var(key) {
            if let Some(norm) = normalize_proxy(&val) {
                return Some(norm);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(p) = detect_windows_registry_proxy() {
            return Some(p);
        }
    }

    None
}

pub fn normalize_proxy(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Windows ProxyServer may be formatted as "http=127.0.0.1:7877;https=127.0.0.1:7877"
    if trimmed.contains('=') {
        let mut fallback = None;
        for part in trimmed.split(';') {
            let p = part.trim();
            if let Some((scheme, addr)) = p.split_once('=') {
                let s = scheme.trim().to_ascii_lowercase();
                let a = addr.trim();
                if a.is_empty() {
                    continue;
                }
                if s == "https" {
                    return Some(ensure_scheme(a, "http"));
                }
                if s == "http" && fallback.is_none() {
                    fallback = Some(ensure_scheme(a, "http"));
                }
                if (s == "socks" || s == "socks5") && fallback.is_none() {
                    fallback = Some(ensure_scheme(a, "socks5"));
                }
            }
        }
        return fallback;
    }
    Some(ensure_scheme(trimmed, "http"))
}

fn ensure_scheme(addr: &str, default_scheme: &str) -> String {
    if addr.contains("://") {
        addr.to_string()
    } else {
        format!("{default_scheme}://{addr}")
    }
}

#[cfg(target_os = "windows")]
fn detect_windows_registry_proxy() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let sub = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = sub.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = sub.get_value("ProxyServer").ok()?;
    normalize_proxy(&server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_proxy_formats() {
        assert_eq!(
            normalize_proxy("127.0.0.1:7877").as_deref(),
            Some("http://127.0.0.1:7877")
        );
        assert_eq!(
            normalize_proxy("http=127.0.0.1:7877;https=127.0.0.1:7878").as_deref(),
            Some("http://127.0.0.1:7878")
        );
        assert_eq!(
            normalize_proxy("socks5://127.0.0.1:1080").as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(normalize_proxy("   "), None);
    }
}
