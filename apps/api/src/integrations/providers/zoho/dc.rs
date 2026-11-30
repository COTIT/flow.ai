//! Zoho data centres (facts §0, §1a): fixed API and accounts hosts. `jp`, `com.cn`, `sa` have no
//! documented accounts host, so they are refused until Z-L16.

/// Data centres a connection may name (`config.data_centre`).
pub const SUPPORTED: &[&str] = &["com", "eu", "in", "com.au", "ca"];

/// Scheme + host of the API and of the accounts (token) server, no trailing slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub api: String,
    pub accounts: String,
}

/// Hosts of a supported data centre.
pub fn endpoints(dc: &str) -> Option<Endpoints> {
    let accounts = match dc {
        "ca" => "https://accounts.zohocloud.ca".to_owned(),
        "com" | "eu" | "in" | "com.au" => format!("https://accounts.zoho.{dc}"),
        _ => return None,
    };
    Some(Endpoints {
        api: format!("https://www.zohoapis.{dc}"),
        accounts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoho_dc_table_matches_the_docs() {
        let e = endpoints("com").unwrap();
        assert_eq!(e.api, "https://www.zohoapis.com");
        assert_eq!(e.accounts, "https://accounts.zoho.com");
        assert_eq!(
            endpoints("com.au").unwrap().accounts,
            "https://accounts.zoho.com.au"
        );
        let ca = endpoints("ca").unwrap();
        assert_eq!(
            (ca.api.as_str(), ca.accounts.as_str()),
            ("https://www.zohoapis.ca", "https://accounts.zohocloud.ca")
        );
        assert!(SUPPORTED.iter().all(|d| endpoints(d).is_some()));
        for d in ["jp", "com.cn", "sa", "", "evil.com"] {
            assert!(endpoints(d).is_none(), "{d}");
        }
    }
}
