//! Authorization predicates shared by the connection handler.
//! Kept free of runtime state so the pairing and input rules can be unit tested.

pub const MAX_POINTER_DELTA: i32 = 4096;
pub const PAIRING_WINDOW_MS: u64 = 10 * 60 * 1000;
pub const PAIRING_WINDOW_LIMIT: usize = 5;

pub fn pairing_may_finalize(
    from_pairing_peer: bool,
    local_confirmed: bool,
    peer_confirmed: bool,
    expired: bool,
) -> bool {
    from_pairing_peer && local_confirmed && peer_confirmed && !expired
}

pub fn pairing_message_allowed(from_pairing_peer: bool, expired: bool) -> bool {
    from_pairing_peer && !expired
}

pub fn remote_input_allowed(receiving: bool, controller: Option<&str>, sender: &str) -> bool {
    receiving && controller == Some(sender)
}

pub fn session_lifecycle_allowed(
    controlled: bool,
    controller: Option<&str>,
    sender_armed: bool,
    sender: &str,
) -> bool {
    if controlled {
        controller == Some(sender)
    } else {
        sender_armed
    }
}

pub fn clamp_delta(value: i32) -> i32 {
    value.clamp(-MAX_POINTER_DELTA, MAX_POINTER_DELTA)
}

pub fn pairing_rate_allows(starts: &[u64], now: u64) -> bool {
    starts
        .iter()
        .filter(|started| now.saturating_sub(**started) < PAIRING_WINDOW_MS)
        .count()
        < PAIRING_WINDOW_LIMIT
}

pub fn download_host_allowed(host: &str) -> bool {
    matches!(
        host,
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_requires_both_confirmations() {
        assert!(!pairing_may_finalize(true, false, true, false));
        assert!(!pairing_may_finalize(true, true, false, false));
        assert!(!pairing_may_finalize(false, true, true, false));
        assert!(!pairing_may_finalize(true, true, true, true));
        assert!(pairing_may_finalize(true, true, true, false));
    }

    #[test]
    fn input_is_limited_to_the_controller() {
        assert!(remote_input_allowed(true, Some("peer-a"), "peer-a"));
        assert!(!remote_input_allowed(true, Some("peer-a"), "peer-b"));
        assert!(!remote_input_allowed(false, Some("peer-a"), "peer-a"));
    }

    #[test]
    fn controlled_side_ignores_lifecycle_from_other_peers() {
        assert!(session_lifecycle_allowed(true, Some("peer-a"), false, "peer-a"));
        assert!(!session_lifecycle_allowed(true, Some("peer-a"), true, "peer-b"));
        assert!(session_lifecycle_allowed(false, None, true, "peer-b"));
        assert!(!session_lifecycle_allowed(false, None, false, "peer-b"));
    }

    #[test]
    fn pairing_attempts_are_capped() {
        let now = 1_000_000;
        let recent = vec![now - 1, now - 2, now - 3, now - 4, now - 5];
        assert!(!pairing_rate_allows(&recent, now));
        assert!(pairing_rate_allows(&recent[..4], now));
        assert!(pairing_rate_allows(&[now - PAIRING_WINDOW_MS - 1], now));
    }

    #[test]
    fn update_redirects_stay_on_github() {
        assert!(download_host_allowed("github.com"));
        assert!(download_host_allowed("objects.githubusercontent.com"));
        assert!(!download_host_allowed("example.com"));
        assert!(!download_host_allowed("127.0.0.1"));
    }

    #[test]
    fn pointer_deltas_are_clamped() {
        assert_eq!(clamp_delta(20), 20);
        assert_eq!(clamp_delta(50_000), MAX_POINTER_DELTA);
        assert_eq!(clamp_delta(-50_000), -MAX_POINTER_DELTA);
    }
}
