//! Connection lifecycle: adopting TLS connections, pairing, session control
//! messages and automatic reconnection. Each paired device owns its session.

use super::net::{Established, HelloInfo};
use super::*;
use glide_core::pairing_code;
use tokio::sync::mpsc;

/// Stable reason codes shared with the UI. Kept short and additive so older
/// peers (which only know `reason`) keep showing the Italian text.
pub const DENY_BUSY_PEER: &str = "sessionBusyPeer";
pub const DENY_BUSY_DEVICE: &str = "sessionBusyDevice";
pub const DENY_MISSING_PERMISSIONS: &str = "missingPermissions";
pub const DENY_CONTROL_NOT_ALLOWED: &str = "controlNotAllowed";

/// Maps the Italian text sent by Glide 0.3.0 / 1.0.0 peers to a reason code,
/// so a new build can localize denials coming from an older computer.
pub fn legacy_deny_code(reason: &str) -> Option<&'static str> {
    match reason.trim() {
        "Un altro computer sta già controllando." => Some(DENY_BUSY_PEER),
        "Questo computer è già controllato da un altro dispositivo." => Some(DENY_BUSY_DEVICE),
        "Autorizzazioni mancanti su questo computer. Aprilo e completa la configurazione." => {
            Some(DENY_MISSING_PERMISSIONS)
        }
        _ => None,
    }
}

impl Runtime {
    fn adopt_connection(&mut self, addr: SocketAddr, est: Established, mode: HelloMode) -> String {
        let Established {
            reader,
            writer: write_half,
            hello,
            ..
        } = est;
        let peer_id = hello.device_id.clone();
        let conn_id = self.next_conn_id;
        record(format!("connected conn={conn_id} peer={:.8} mode={mode:?}",peer_id));
        self.next_conn_id += 1;
        let (writer, writer_rx) = mpsc::unbounded_channel();
        let reader_task = net::spawn_reader(conn_id, reader, self.events.clone());
        let writer_task = net::spawn_writer(conn_id, write_half, writer_rx, self.events.clone());
        self.conns.insert(
            peer_id.clone(),
            ActiveConn {
                id: conn_id,
                addr,
                hello,
                mode,
                writer,
                reader_task,
                writer_task,
                last_rx: Instant::now(),
                probe: None,
            },
        );
        peer_id
    }

    pub async fn handle_incoming(&mut self, addr: SocketAddr, est: Established) -> bool {
        match est.hello.mode {
            HelloMode::Session => self.adopt_session(addr, est),
            HelloMode::Pair => self.adopt_pairing(addr, est, false),
        }
    }

    fn peer_name(&self, peer_id: &str) -> String {
        self.store
            .peer(peer_id)
            .map(|peer| peer.name.clone())
            .unwrap_or_else(|| "il computer remoto".to_string())
    }

    fn adopt_session(&mut self, addr: SocketAddr, est: Established) -> bool {
        let hello: HelloInfo = est.hello.clone();
        let peer_id = hello.device_id.clone();
        if self.dialing.contains(&peer_id) && self.should_dial(&peer_id) {
            // Simultaneous dial + accept: the lower device id keeps its outgoing attempt.
            return false;
        }
        if self.conns.contains_key(&peer_id) {
            return false;
        }
        let Some(peer) = self.store.peer(&peer_id).cloned() else {
            let text = format!("Tentativo di connessione da {} non associato.", hello.name);
            self.set_notice_key(
                "warning",
                "notice.unpairedAttempt",
                vec![hello.name.clone()],
                text,
            );
            return true;
        };
        if hello.cert_der != peer.cert_der {
            self.set_notice_key(
                "warning",
                "notice.certMismatch",
                Vec::new(),
                "Il certificato del computer remoto non corrisponde a quello associato.",
            );
            return true;
        }

        let was_reconnecting = matches!(self.stage, Stage::Reconnecting);
        let was_paused = matches!(self.stage, Stage::Paused);
        let prev_control = self.control.clone();
        self.dialing.remove(&peer_id);
        self.pending.retain(|item| item != "connection" && item != "pairing");
        self.manual_dial = None;
        self.adopt_connection(addr, est, HelloMode::Session);
        self.auto_connect = true;
        self.peer_permissions.remove(&peer_id);
        self.peer_screens.remove(&peer_id);
        self.peer_monitors.remove(&peer_id);
        self.peer_clipboard_enabled.remove(&peer_id);
        self.reconnects.remove(&peer_id);

        if let Some(stored) = self.store.peer_mut(&peer_id) {
            stored.name = hello.name.clone();
            if !hello.model.is_empty() {
                stored.model = hello.model.clone();
            }
            if !hello.platform.is_empty() {
                stored.platform = hello.platform.clone();
            }
            stored.last_seen_at = Some(now_ms());
            let _ = self.store.save(&self.dir);
        }
        self.remember_peer_monitors(&peer_id, &hello.monitors, hello.width, hello.height);
        self.discovered.insert(
            peer_id.clone(),
            PeerEntry {
                name: hello.name.clone(),
                platform: hello.platform.clone(),
                width: hello.width,
                height: hello.height,
                monitors: hello.monitors.clone(),
                addr,
                last_seen: Instant::now(),
                last_seen_ms: now_ms(),
            },
        );

        let summary = hello.summary();
        let role = prev_control
            .as_ref()
            .filter(|control| control.target.as_deref() == Some(peer_id.as_str()))
            .map(|control| control.role)
            .unwrap_or(SessionRole::Controller);
        self.sessions.insert(
            peer_id.clone(),
            SessionState {
                session_id: session_id(&self.identity.device_id, &peer_id),
                role,
                peer: summary,
                connected_at: now_ms(),
                stream_started_at: None,
                paused_at: None,
            },
        );

        self.send_to(&peer_id, WireMessage::Ready);
        self.send_permissions_to(&peer_id);
        self.send_to(
            &peer_id,
            WireMessage::LayoutSync {
                entries: self.layout_entries(),
            },
        );
        self.send_to(
            &peer_id,
            WireMessage::ClipboardPref {
                enabled: self.store.settings.clipboard_sync,
            },
        );
        self.reconcile_default_layout();

        if was_reconnecting {
            let text = format!("Riconnesso a {}.", hello.name);
            self.set_notice_key(
                "success",
                "notice.reconnected",
                vec![hello.name.clone()],
                text,
            );
        }

        if was_reconnecting {
            if let Some(control) = prev_control {
                if control.target.as_deref() == Some(peer_id.as_str()) {
                    match control.role {
                        SessionRole::Controller if !was_paused => {
                            self.control = Some(control);
                            self.pending.push("session".to_string());
                            self.send_to(&peer_id, WireMessage::SessionStart);
                            self.stage = Stage::Remote;
                            self.arm_edges();
                            return true;
                        }
                        SessionRole::Controlled => {
                            self.control = Some(control);
                            self.stage = if was_paused { Stage::Paused } else { Stage::Remote };
                            self.arm_edges();
                            return true;
                        }
                        _ => {}
                    }
                }
            }
        }
        self.sync_stage();
        true
    }

    fn adopt_pairing(&mut self, addr: SocketAddr, est: Established, host: bool) -> bool {
        let hello = est.hello.clone();
        let peer_id = hello.device_id.clone();
        if matches!(self.stage, Stage::Remote | Stage::Paused | Stage::Pairing) {
            return false;
        }
        let now = now_ms();
        self.pairing_starts
            .retain(|started| now.saturating_sub(*started) < guard::PAIRING_WINDOW_MS);
        if !guard::pairing_rate_allows(&self.pairing_starts, now) {
            return false;
        }
        if self.store.has_peer(&peer_id) {
            return false;
        }
        if self.conns.contains_key(&peer_id) || self.pairing.is_some() {
            return false;
        }
        self.pairing_starts.push(now);
        if self.dialing.contains(&peer_id) && self.should_dial(&peer_id) {
            // Both computers started pairing: the lower id keeps its outgoing dial.
            return false;
        }
        let code = pairing_code(&est.channel_binding, &self.identity.device_id, &hello.device_id);
        let peer = hello.summary();
        let invite_id = format!("inv-{now}");
        self.adopt_connection(addr, est, HelloMode::Pair);
        self.pairing = Some(PairingState {
            invite_id,
            code,
            host,
            peer,
            created_at: now,
            expires_at: now + PAIRING_TTL_MS,
            local_confirmed: false,
            peer_confirmed: false,
        });
        self.pending.retain(|item| item != "pairing");
        self.dialing.remove(&peer_id);
        self.manual_dial = None;
        self.stage = Stage::Pairing;
        self.clear_notice();
        self.stop_input();
        self.arm_edges();
        true
    }

    pub fn finalize_pairing(&mut self) {
        let Some(pairing) = self.pairing.take() else { return };
        let peer_id = pairing.peer.device_id.clone();
        let cert_der = self
            .conns
            .get(&peer_id)
            .map(|conn| conn.hello.cert_der.clone())
            .unwrap_or_default();
        if !self.store.has_peer(&peer_id) {
            self.store.peers.push(StoredPeer {
                device_id: peer_id.clone(),
                name: pairing.peer.name.clone(),
                model: pairing.peer.model.clone(),
                cert_der,
                platform: pairing.peer.platform.clone(),
                side_of_peer: None,
                paired_at: now_ms(),
                last_seen_at: Some(now_ms()),
                screen_width: self.peer_screen_dims(&peer_id).0,
                screen_height: self.peer_screen_dims(&peer_id).1,
                monitors: self.peer_monitor_list(&peer_id),
                allow_control: false,
            });
            if let Err(error) = self.store.save(&self.dir) {
                self.store.peers.pop();
                self.close_pairing_connection();
                self.sync_stage();
                record(format!("could not save pairing: {error:#}"));
                self.set_notice_key(
                    "warning",
                    "notice.pairingSaveFailed",
                    Vec::new(),
                    "Impossibile salvare l’associazione.",
                );
                return;
            }
        }
        self.auto_connect = true;
        if let Some(conn) = self.conns.get_mut(&peer_id) {
            conn.mode = HelloMode::Session;
        }
        self.sessions.insert(
            peer_id.clone(),
            SessionState {
                session_id: session_id(&self.identity.device_id, &peer_id),
                role: SessionRole::Controller,
                peer: pairing.peer.clone(),
                connected_at: now_ms(),
                stream_started_at: None,
                paused_at: None,
            },
        );
        self.send_to(&peer_id, WireMessage::PairSaved);
        self.send_to(&peer_id, WireMessage::Ready);
        self.send_permissions_to(&peer_id);
        self.send_to(
            &peer_id,
            WireMessage::LayoutSync {
                entries: self.layout_entries(),
            },
        );
        self.send_to(
            &peer_id,
            WireMessage::ClipboardPref {
                enabled: self.store.settings.clipboard_sync,
            },
        );
        self.reconcile_default_layout();
        self.sync_stage();
        let name = pairing.peer.name.clone();
        self.set_notice_key(
            "success",
            "notice.pairingComplete",
            vec![name.clone()],
            format!("Associazione completata con {}.", name),
        );
    }

    pub async fn handle_dial_result(
        &mut self,
        addr: SocketAddr,
        mode: HelloMode,
        result: Result<Established, String>,
    ) -> bool {
        let peer_id = match &result {
            Ok(est) => est.hello.device_id.clone(),
            Err(_) => self
                .discovered
                .iter()
                .find(|(_, entry)| entry.addr == addr)
                .map(|(id, _)| id.clone())
                .unwrap_or_default(),
        };
        self.dialing.remove(&peer_id);
        let intended = self.manual_dial.clone();
        self.manual_dial = None;
        self.pending.retain(|item| item != "connection" && item != "pairing");
        match mode {
            HelloMode::Pair => match result {
                Ok(est) if intended.as_deref().is_some_and(|id| id != est.hello.device_id) => {
                    self.set_notice_key(
                        "warning",
                        "notice.pairingIdentityMismatch",
                        Vec::new(),
                        "Il computer raggiunto non è quello selezionato.",
                    );
                    true
                }
                Ok(est) => self.adopt_pairing(addr, est, true),
                Err(_) => {
                    if self.conns.contains_key(&peer_id) {
                        return false;
                    }
                    self.set_notice_key(
                        "error",
                        "notice.pairingFailed",
                        Vec::new(),
                        "Impossibile raggiungere il dispositivo. Verifica che Glide sia aperto sull'altro computer.",
                    );
                    true
                }
            },
            HelloMode::Session => match result {
                Ok(est) => self.adopt_session(addr, est),
                Err(_) => {
                    if self.conns.contains_key(&peer_id) {
                        return false;
                    }
                    if !peer_id.is_empty() {
                        self.schedule_reconnect(&peer_id);
                    }
                    self.sync_stage();
                    true
                }
            },
        }
    }

    pub fn schedule_reconnect(&mut self, peer_id: &str) {
        if !self.auto_connect || !self.store.has_peer(peer_id) {
            return;
        }
        self.reconnects.insert(
            peer_id.to_string(),
            ReconnectState {
                attempt: 0,
                max_attempts: MAX_RECONNECT_ATTEMPTS,
                next_at: Instant::now() + Duration::from_millis(800),
            },
        );
    }

    pub async fn handle_message(&mut self, conn_id: u64, message: WireMessage) -> bool {
        let Some((peer_id, mode)) = self
            .conns
            .iter()
            .find(|(_, conn)| conn.id == conn_id)
            .map(|(id, conn)| (id.clone(), conn.mode))
        else {
            return false;
        };
        if let Some(conn) = self.conns.get_mut(&peer_id) {
            conn.last_rx = Instant::now();
        }

        if mode != HelloMode::Session
            && !matches!(
                &message,
                WireMessage::PairConfirm
                    | WireMessage::PairReject
                    | WireMessage::PairSaved
                    | WireMessage::Ping { .. }
                    | WireMessage::Pong { .. }
            )
        {
            return false;
        }
        if matches!(
            &message,
            WireMessage::EnterGrant | WireMessage::EnterDeny { .. }
                | WireMessage::Leave { .. } | WireMessage::Abort
        ) && self.control.as_ref().and_then(|control| control.target.as_deref())
            != Some(peer_id.as_str())
        {
            return false;
        }
        let event=match &message {
            WireMessage::EnterRequest{..}=>"enter_request",
            WireMessage::EnterGrant=>"enter_grant",
            WireMessage::EnterDeny{..}=>"enter_deny",
            WireMessage::Leave{..}=>"leave",
            WireMessage::Abort=>"abort",
            _=>"",
        };
        // Only the peer holding the pointer can complete or release a handoff.
        if matches!(&message, WireMessage::EnterGrant | WireMessage::EnterDeny { .. }
            | WireMessage::Leave { .. } | WireMessage::Abort)
            && self.control.as_ref().and_then(|c| c.target.as_deref()) != Some(peer_id.as_str())
        {
            return false;
        }
        if !event.is_empty(){
            record(format!("rx={event} conn={conn_id} phase={} state={:?} target_match={} permissions={}",self.phase_label(),self.input,self.control.as_ref().and_then(|c|c.target.as_deref())==Some(&peer_id),self.permissions.all_granted()));
        }
        match message {
            WireMessage::Hello { .. } | WireMessage::Ready => false,
            packet @ (WireMessage::UpdateOffer {..} | WireMessage::UpdatePull {..} | WireMessage::UpdateData {..}) => {
                if mode == HelloMode::Session {
                    self.updates.packet(conn_id,packet);
                }
                false
            }
            WireMessage::PermissionsInfo {
                updates_v1,
                accessibility,
                input_monitoring,
                post_events,
                width,
                height,
                monitors,
            } => {
                if mode != HelloMode::Session {
                    return false;
                }
                if updates_v1 {
                    self.updates.connect(conn_id,self.conns[&peer_id].writer.clone());
                }
                self.peer_permissions.insert(
                    peer_id.clone(),
                    PermissionsView {
                        accessibility,
                        input_monitoring,
                        post_events,
                    },
                );
                self.remember_peer_monitors(&peer_id, &monitors, width, height);
                true
            }
            WireMessage::LayoutSync { entries } => {
                let mut changed = false;
                for entry in entries {
                    if self.merge_layout(&entry.device_id, entry.x, entry.y, entry.fine, entry.rev) {
                        changed = true;
                    }
                }
                if changed {
                    self.reconcile_default_layout();
                    self.arm_edges();
                }
                changed
            }
            WireMessage::LayoutUpdate { device_id, x, y, fine, rev } => {
                let changed = self.merge_layout(&device_id, x, y, fine, rev);
                if changed {
                    self.reconcile_default_layout();
                    self.arm_edges();
                }
                changed
            }
            WireMessage::ClipboardPref { enabled } => {
                if mode != HelloMode::Session {
                    return false;
                }
                self.peer_clipboard_enabled.insert(peer_id, enabled);
                false
            }
            WireMessage::PairConfirm => {
                let Some(pairing) = self.pairing.as_ref() else {
                    return false;
                };
                if !guard::pairing_message_allowed(
                    pairing.peer.device_id == peer_id,
                    now_ms() >= pairing.expires_at,
                ) {
                    return false;
                }
                if let Some(pairing) = &mut self.pairing {
                    pairing.peer_confirmed = true;
                } else {
                    return false;
                }
                if self
                    .pairing
                    .as_ref()
                    .map(|pairing| pairing.local_confirmed)
                    .unwrap_or(false)
                {
                    self.finalize_pairing();
                }
                true
            }
            WireMessage::PairReject => {
                let Some(pairing) = self.pairing.as_ref() else {
                    return false;
                };
                if pairing.peer.device_id != peer_id {
                    return false;
                }
                self.pairing = None;
                self.close_pairing_connection();
                self.sync_stage();
                self.set_notice_key("warning", "notice.pairingRejectedByPeer", Vec::new(), "L'altro computer ha rifiutato l'associazione.");
                true
            }
            WireMessage::PairSaved => {
                let Some(pairing) = self.pairing.as_ref() else {
                    return false;
                };
                if !guard::pairing_may_finalize(
                    pairing.peer.device_id == peer_id,
                    pairing.local_confirmed,
                    pairing.peer_confirmed,
                    now_ms() >= pairing.expires_at,
                ) {
                    return false;
                }
                self.finalize_pairing();
                true
            }
            WireMessage::SessionStart => self.handle_session_start(&peer_id),
            WireMessage::SessionStarted => {
                // Only meaningful while we actually hold the pointer; a late
                // confirmation from a peer after we yielded is ignored.
                if !self.is_controller() || matches!(self.stage, Stage::Paused) {
                    return false;
                }
                if let Some(session) = self.sessions.get_mut(&peer_id) {
                    session.role = SessionRole::Controller;
                    session.stream_started_at = Some(now_ms());
                    session.paused_at = None;
                }
                self.pending.retain(|item| item != "session");
                self.stage = Stage::Remote;
                self.clear_notice();
                self.arm_edges();
                true
            }
            WireMessage::SessionDeny { reason, code } => {
                let was_controller = self.is_controller();
                self.pending.retain(|item| item != "session");
                if was_controller {
                    let peer_name = self.peer_name(&peer_id);
                    let resolved = if code.is_empty() {
                        legacy_deny_code(&reason).unwrap_or("")
                    } else {
                        code.as_str()
                    };
                    let text = format!("{}: {}", peer_name, reason);
                    match resolved {
                        DENY_BUSY_PEER => self.set_notice_key(
                            "warning",
                            "notice.sessionDenied.busyPeer",
                            vec![peer_name],
                            text,
                        ),
                        DENY_BUSY_DEVICE => self.set_notice_key(
                            "warning",
                            "notice.sessionDenied.busyDevice",
                            vec![peer_name],
                            text,
                        ),
                        DENY_MISSING_PERMISSIONS => self.set_notice_key(
                            "warning",
                            "notice.sessionDenied.missingPermissions",
                            vec![peer_name],
                            text,
                        ),
                        DENY_CONTROL_NOT_ALLOWED => self.set_notice_key(
                            "warning",
                            "notice.sessionDenied.controlNotAllowed",
                            vec![peer_name],
                            text,
                        ),
                        _ => self.set_notice("warning", text),
                    };
                    true
                } else {
                    false
                }
            }
            WireMessage::SessionPause => {
                if matches!(self.stage, Stage::Remote) && self.session_lifecycle_from(&peer_id) {
                    self.pause_remote(false);
                    true
                } else {
                    false
                }
            }
            WireMessage::SessionResume => {
                if matches!(self.stage, Stage::Paused) && self.session_lifecycle_from(&peer_id) {
                    self.resume_remote(false);
                    true
                } else {
                    false
                }
            }
            WireMessage::SessionEnd => {
                if matches!(self.stage, Stage::Remote | Stage::Paused)
                    && self.session_lifecycle_from(&peer_id)
                {
                    self.stop_input();
                    self.pending.retain(|item| item != "session");
                    self.go_ready();
                    true
                } else {
                    false
                }
            }
            WireMessage::EnterRequest { edge, ratio } => {
                if !matches!(self.stage, Stage::Remote)
                    || !self.is_controlled()
                    || self.control.as_ref().and_then(|c| c.target.as_deref()) != Some(peer_id.as_str())
                {
                    return false;
                }
                if !matches!(self.input, InputMode::Idle) {
                    return false;
                }
                if !self.permissions.all_granted() {
                    self.send_to(
                        &peer_id,
                        WireMessage::EnterDeny {
                            reason: "Autorizzazioni mancanti su questo computer. Aprilo e completa la configurazione.".to_string(),
                            code: DENY_MISSING_PERMISSIONS.to_string(),
                        },
                    );
                    return false;
                }
                crate::platform::begin_receiving(edge, ratio);
                self.input = InputMode::Receiving;
                record(format!("enter granted conn={conn_id}"));
                self.send_to(&peer_id, WireMessage::EnterGrant);
                true
            }
            WireMessage::EnterGrant => {
                if !matches!(self.input, InputMode::Entering { .. }) {
                    return false;
                }
                if !matches!(self.stage, Stage::Remote) || !self.is_controller() {
                    return false;
                }
                crate::platform::begin_sending();
                #[cfg(target_os = "macos")]
                {
                    let (detach, hide) = crate::platform::cursor_status();
                    record(format!("local cursor detach={detach} hide={hide}"));
                }
                self.input = InputMode::Capturing;
                true
            }
            WireMessage::EnterDeny { reason, code } => {
                if !matches!(self.input, InputMode::Entering { .. }) {
                    return false;
                }
                self.input = InputMode::Idle;
                self.stop_input();
                if let Some(control) = &mut self.control {
                    control.release_input_target();
                }
                self.arm_edges();
                let resolved = if code.is_empty() {
                    legacy_deny_code(&reason).unwrap_or("")
                } else {
                    code.as_str()
                };
                if resolved == DENY_MISSING_PERMISSIONS {
                    self.set_notice_key(
                        "warning",
                        "notice.enterDenied.missingPermissions",
                        Vec::new(),
                        reason,
                    );
                } else {
                    self.set_notice("warning", reason);
                }
                true
            }
            WireMessage::Move { dx, dy } => {
                if self.accepts_remote_input(&peer_id) {
                    crate::platform::inject_move(guard::clamp_delta(dx), guard::clamp_delta(dy));
                }
                false
            }
            WireMessage::Button { button, down } => {
                if self.accepts_remote_input(&peer_id) && button <= 4 {
                    crate::platform::inject_button(button, down);
                }
                false
            }
            WireMessage::Scroll {
                dx,
                dy,
                continuous,
                phase,
                momentum,
            } => {
                if self.accepts_remote_input(&peer_id) {
                    crate::platform::inject_scroll(
                        guard::clamp_delta(dx),
                        guard::clamp_delta(dy),
                        continuous,
                        phase,
                        momentum,
                    );
                }
                false
            }
            WireMessage::GestureZoom {
                magnification,
                phase,
            } => {
                if self.accepts_remote_input(&peer_id) && magnification.is_finite() {
                    crate::platform::inject_gesture_zoom(magnification.clamp(-4.0, 4.0), phase);
                }
                false
            }
            WireMessage::GestureRotate { rotation, phase } => {
                if self.accepts_remote_input(&peer_id) && rotation.is_finite() {
                    crate::platform::inject_gesture_rotate(rotation.clamp(-360.0, 360.0), phase);
                }
                false
            }
            WireMessage::GestureDock {
                motion,
                progress,
                phase,
                exit,
            } => {
                if self.accepts_remote_input(&peer_id) && progress.is_finite() {
                    crate::platform::inject_gesture_dock(motion, progress.clamp(0.0, 1.0), phase, exit);
                }
                false
            }
            WireMessage::GestureSwipe { delta_x } => {
                if self.accepts_remote_input(&peer_id) && delta_x.is_finite() {
                    crate::platform::inject_gesture_swipe(delta_x.clamp(-4.0, 4.0));
                }
                false
            }
            WireMessage::GestureSmartZoom => false,
            WireMessage::Key {
                keycode,
                action,
                flags,
                is_modifier,
            } => {
                if self.accepts_remote_input(&peer_id) {
                    crate::platform::inject_key(keycode, action, flags, is_modifier);
                }
                false
            }
            WireMessage::Leave { ratio } => {
                if !matches!(self.input, InputMode::Capturing) {
                    return false;
                }
                let side = self.direction_to_peer(&peer_id).unwrap_or(Side::Right);
                crate::platform::restore_local_cursor(side, ratio);
                self.input = InputMode::Idle;
                if let Some(control) = &mut self.control {
                    control.release_input_target();
                }
                self.arm_edges();
                true
            }
            WireMessage::Abort => {
                if matches!(self.input, InputMode::Idle) {
                    return false;
                }
                let was_receiving = matches!(self.input, InputMode::Receiving);
                self.input = InputMode::Idle;
                self.stop_input();
                if let Some(control) = &mut self.control {
                    control.release_input_target();
                }
                self.arm_edges();
                if was_receiving {
                    self.set_notice_key("info", "notice.controlInterrupted", Vec::new(), "Controllo interrotto.");
                } else {
                    self.set_notice_key("info", "notice.controlAborted", Vec::new(), "Controllo remoto interrotto.");
                }
                true
            }
            WireMessage::Clipboard { text } => self.handle_clipboard_remote(&peer_id, text),
            WireMessage::Ping { nonce } => {
                self.send_to(&peer_id, WireMessage::Pong { nonce });
                false
            }
            WireMessage::Pong { nonce } => {
                if let Some(conn) = self.conns.get_mut(&peer_id) {
                    if let Some((_, sent)) = conn.probe.filter(|(n,_)| *n == nonce) {
                        conn.probe = None;
                        if matches!(self.stage, Stage::Remote) {
                            record(format!("pointer link conn={conn_id} rtt_us={}",sent.elapsed().as_micros()));
                        }
                    }
                }
                false
            },
        }
    }

    fn arm_as_controlled(&mut self, peer_id: &str) -> bool {
        let Some(peer) = self.store.peer(peer_id).map(|peer| DeviceSummary {
            device_id: peer.device_id.clone(),
            name: peer.name.clone(),
            model: peer.model.clone(),
            platform: peer.platform.clone(),
        }) else {
            return false;
        };
        self.stop_input();
        self.pending.retain(|item| item != "session");
        self.sessions.insert(
            peer_id.to_string(),
            SessionState {
                session_id: session_id(&self.identity.device_id, peer_id),
                role: SessionRole::Controlled,
                peer,
                connected_at: now_ms(),
                stream_started_at: Some(now_ms()),
                paused_at: None,
            },
        );
        self.control = Some(ControlState {
            role: SessionRole::Controlled,
            target: Some(peer_id.to_string()),
            paused: false,
        });
        self.stage = Stage::Remote;
        self.arm_edges();
        self.send_to(peer_id, WireMessage::SessionStarted);
        true
    }

    fn accepts_remote_input(&self, peer_id: &str) -> bool {
        guard::remote_input_allowed(
            matches!(self.input, InputMode::Receiving),
            self.control.as_ref().and_then(|control| control.target.as_deref()),
            peer_id,
        )
    }

    fn session_lifecycle_from(&self, peer_id: &str) -> bool {
        let armed = self
            .sessions
            .get(peer_id)
            .and_then(|session| session.stream_started_at)
            .is_some();
        guard::session_lifecycle_allowed(
            self.is_controlled(),
            self.control.as_ref().and_then(|control| control.target.as_deref()),
            armed,
            peer_id,
        )
    }

    fn handle_session_start(&mut self, peer_id: &str) -> bool {
        if !matches!(self.stage, Stage::Ready | Stage::Remote | Stage::Paused) {
            return false;
        }
        if !self
            .store
            .peer(peer_id)
            .map(|peer| peer.allow_control)
            .unwrap_or(false)
        {
            self.send_to(
                peer_id,
                WireMessage::SessionDeny {
                    reason: "Il controllo remoto da questo computer non è ancora consentito."
                        .to_string(),
                    code: DENY_CONTROL_NOT_ALLOWED.to_string(),
                },
            );
            let name = self.peer_name(peer_id);
            self.set_notice_key(
                "warning",
                "notice.controlRequest",
                vec![name.clone()],
                format!("{name} chiede di controllare questo computer. Consenti il controllo da Glide."),
            );
            return true;
        }
        if self.is_controller() {
            if self.should_dial(peer_id) {
                // Both asked for control: the lower device id keeps the pointer.
                self.send_to(
                    peer_id,
                    WireMessage::SessionDeny {
                        reason: "Un altro computer sta già controllando.".to_string(),
                        code: DENY_BUSY_PEER.to_string(),
                    },
                );
                return false;
            }
            // A lower-id computer asked to drive: yield to it.
            return self.arm_as_controlled(peer_id);
        }
        if self.is_controlled() {
            let same = self.control.as_ref().and_then(|c| c.target.as_deref())
                == Some(peer_id);
            if same {
                self.send_to(peer_id, WireMessage::SessionStarted);
                return false;
            }
            if !matches!(self.input, InputMode::Idle) {
                self.send_to(
                    peer_id,
                    WireMessage::SessionDeny {
                        reason: "Questo computer è già controllato da un altro dispositivo."
                            .to_string(),
                        code: DENY_BUSY_DEVICE.to_string(),
                    },
                );
                return false;
            }
            // Armed for another controller but idle: the new controller wins.
            return self.arm_as_controlled(peer_id);
        }
        if !self.permissions.all_granted() {
            self.send_to(
                peer_id,
                WireMessage::SessionDeny {
                    reason: "Autorizzazioni mancanti su questo computer. Aprilo e completa la configurazione."
                        .to_string(),
                    code: DENY_MISSING_PERMISSIONS.to_string(),
                },
            );
            self.pending.retain(|item| item != "session");
            self.stage = Stage::Permissions {
                missing: self.permissions.missing(),
                resume: Resume::Ready,
            };
            return true;
        }
        if self.arm_as_controlled(peer_id) {
            self.clear_notice();
            true
        } else {
            false
        }
    }

    fn handle_clipboard_remote(&mut self, peer_id: &str, text: String) -> bool {
        if !self.store.settings.clipboard_sync
            || self.peer_clipboard_enabled.get(peer_id) != Some(&true)
        {
            return false;
        }
        if !matches!(self.stage, Stage::Remote | Stage::Ready) {
            return false;
        }
        if text.is_empty() || text.len() > clipboard::MAX_CLIPBOARD_BYTES {
            return false;
        }
        let hash = clipboard::hash_text(&text);
        if hash == self.last_received_hash || hash == self.last_sent_hash {
            return false;
        }
        self.last_received_hash = hash;
        clipboard::write_remote(&self.app, &self.clipboard, text);
        false
    }

    pub async fn handle_disconnect(&mut self, conn_id: u64, reason: String) -> bool {
        let Some(peer_id) = self
            .conns
            .iter()
            .find(|(_, conn)| conn.id == conn_id)
            .map(|(id, _)| id.clone())
        else {
            return false;
        };
        let kind=match reason.as_str() {
            "timeout di rete"=>"timeout",
            "connessione chiusa"=>"eof",
            s if s.starts_with("invio non riuscito")=>"write",
            _=>"read",
        };
        record(format!("disconnected conn={conn_id} kind={kind} state={:?}",self.input));
        self.close_connection(&peer_id);
        if self.pairing.as_ref().map(|p| p.peer.device_id.as_str()) == Some(peer_id.as_str()) {
            self.pairing = None;
            self.go_ready();
            self.set_notice_key("warning", "notice.pairingInterrupted", Vec::new(), "Connessione interrotta durante l'associazione.");
            return true;
        }
        self.sessions.remove(&peer_id);
        self.peer_permissions.remove(&peer_id);
        self.peer_screens.remove(&peer_id);
        self.peer_monitors.remove(&peer_id);

        let target_lost = self.control.as_ref().and_then(|c| c.target.as_deref()) == Some(peer_id.as_str());
        if target_lost {
            self.stop_input();
            if self.is_controlled() {
                self.control = None;
            } else if let Some(control) = &mut self.control {
                control.release_input_target();
            }
        }
        if self.conns.is_empty() {
            self.control = None;
        }
        self.schedule_reconnect(&peer_id);
        self.sync_stage();
        true
    }
}
