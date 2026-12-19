//! Native input events: edge crossing towards any peer, capture forwarding,
//! return and emergency handling.

use super::*;
use glide_core::Side;
use crate::platform::InputEvent;

impl Runtime {
    fn forward(&self, message: WireMessage) {
        if !matches!(self.input, InputMode::Capturing) {
            return;
        }
        if let Some(target) = self.control.as_ref().and_then(|c| c.target.as_deref()) {
            self.send_to(target, message);
        }
    }

    pub fn handle_input(&mut self, input: InputEvent) -> bool {
        match input {
            InputEvent::Edge { side, ratio } => self.on_edge(side, ratio),
            InputEvent::Emergency => self.on_emergency(),
            InputEvent::Return { ratio } => self.on_return(ratio),
            #[cfg(target_os = "macos")]
            InputEvent::Takeover => self.on_takeover(),
            #[cfg(windows)]
            InputEvent::Takeover { source } => {
                record(format!("windows takeover source={source}"));
                self.on_takeover()
            }
            InputEvent::Move { dx, dy } => {
                self.forward(WireMessage::Move { dx, dy });
                false
            }
            InputEvent::Button { button, down } => {
                self.forward(WireMessage::Button { button, down });
                false
            }
            InputEvent::Scroll {
                dx,
                dy,
                continuous,
                phase,
                momentum,
            } => {
                self.forward(WireMessage::Scroll {
                    dx,
                    dy,
                    continuous,
                    phase,
                    momentum,
                });
                false
            }
            InputEvent::GestureZoom {
                magnification,
                phase,
            } => {
                self.forward(WireMessage::GestureZoom {
                    magnification,
                    phase,
                });
                false
            }
            InputEvent::GestureRotate { rotation, phase } => {
                self.forward(WireMessage::GestureRotate { rotation, phase });
                false
            }
            InputEvent::GestureDock {
                motion,
                progress,
                phase,
                exit,
            } => {
                self.forward(WireMessage::GestureDock {
                    motion,
                    progress,
                    phase,
                    exit,
                });
                false
            }
            InputEvent::GestureSwipe { delta_x } => {
                self.forward(WireMessage::GestureSwipe { delta_x });
                false
            }
            InputEvent::GestureSmartZoom => false,
            InputEvent::Key {
                keycode,
                action,
                flags,
                is_modifier,
            } => {
                self.forward(WireMessage::Key {
                    keycode,
                    action,
                    flags,
                    is_modifier,
                });
                false
            }
        }
    }

    fn on_edge(&mut self, side: Side, ratio: u16) -> bool {
        if !matches!(self.stage, Stage::Remote) || !self.is_controller() {
            return false;
        }
        if !matches!(self.input, InputMode::Idle) || !self.permissions.all_granted() {
            return false;
        }
        let mut candidates: Vec<_> = self.session_conn_ids().into_iter()
            .filter(|id| self.direction_to_peer(id) == Some(side))
            .map(|id| {
                let (dx, dy) = self.relative_offset(&id);
                match side {
                    Side::Left | Side::Right => (dy, dx.abs(), id),
                    Side::Up | Side::Down => (dx, dy.abs(), id),
                }
            }).collect();
        let Some(target) = edge_target(&mut candidates, ratio) else {
            return false;
        };
        record(format!("enter request peer={:.8} side={side:?}",target));
        // A peer that restarted during pause has a fresh connection, but
        // SessionResume alone cannot arm a peer that is still in Ready.
        if self.sessions.get(&target).is_some_and(|session| session.stream_started_at.is_none()) {
            record("enter: restoring session on unarmed connection");
            self.send_to(&target, WireMessage::SessionStart);
        }
        self.send_to(&target, WireMessage::EnterRequest { edge: side, ratio });
        if let Some(control) = &mut self.control {
            control.target = Some(target);
        }
        self.input = InputMode::Entering {
            deadline: Instant::now() + Duration::from_millis(600),
        };
        true
    }

    fn on_emergency(&mut self) -> bool {
        record(format!("on_emergency state={:?}", self.input));
        if !matches!(self.input, InputMode::Capturing | InputMode::Receiving) {
            return false;
        }
        if let Some(target) = self.control.as_ref().and_then(|c| c.target.as_deref()) {
            self.send_to(target, WireMessage::Abort);
        }
        self.input = InputMode::Idle;
        self.stop_input();
        if let Some(control) = &mut self.control {
            control.release_input_target();
        }
        self.arm_edges();
        self.set_notice_key(
            "warning",
            "notice.emergencyStop",
            Vec::new(),
            "Controllo interrotto (Ctrl + Opzione + Esc).",
        );
        true
    }

    fn on_return(&mut self, ratio: u16) -> bool {
        record(format!("on_return state={:?}", self.input));
        if !matches!(self.input, InputMode::Receiving) {
            return false;
        }
        if let Some(target) = self.control.as_ref().and_then(|c| c.target.as_deref()) {
            self.send_to(target, WireMessage::Leave { ratio });
        }
        self.input = InputMode::Idle;
        self.stop_input();
        self.arm_edges();
        true
    }

    fn on_takeover(&mut self) -> bool {
        record(format!("on_takeover state={:?}", self.input));
        if !matches!(self.input, InputMode::Receiving) {
            return false;
        }
        if let Some(target) = self.control.as_ref().and_then(|c| c.target.as_deref()) {
            self.send_to(target, WireMessage::Abort);
        }
        self.input = InputMode::Idle;
        self.stop_input();
        if let Some(control) = &mut self.control {
            control.release_input_target();
        }
        self.arm_edges();
        self.set_notice_key(
            "info",
            "notice.controlReturned",
            Vec::new(),
            "Controllo restituito a questo computer.",
        );
        true
    }
}

// Divide a shared edge into ordered sections so even collinear peers are reachable.
fn edge_target(candidates: &mut [(i32, i32, String)], ratio: u16) -> Option<String> {
    candidates.sort_unstable();
    let index = usize::from(ratio) * candidates.len() / 65536;
    candidates.get(index).map(|(_, _, id)| id.clone())
}

#[test]
fn shared_edge_reaches_each_peer_in_order() {
    let mut peers = vec![(0, 2000, "far".into()), (-300, 1000, "top".into()), (0, 1000, "near".into())];
    assert_eq!(edge_target(&mut peers, 0).as_deref(), Some("top"));
    assert_eq!(edge_target(&mut peers, 32768).as_deref(), Some("near"));
    assert_eq!(edge_target(&mut peers, 65535).as_deref(), Some("far"));
    assert_eq!(edge_target(&mut [], 0), None);
}
