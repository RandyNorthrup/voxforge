//! Opt-in OSC control and meter feedback. Packet handling stays on the UI thread.
use egui::Ui;
use rosc::{OscMessage, OscPacket, OscType};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};
use voxforge_dsp::{Param, Preset};

const LISTEN_PORT: u16 = 9000;
const CONTROLLER: &str = "127.0.0.1:9001";
const DATAGRAM: usize = 1536;
const PACKETS_PER_FRAME: usize = 32;
const METER_INTERVAL: Duration = Duration::from_millis(100);
const VOICES: &str = "/voxforge/preset/";
const XY: &str = "/voxforge/xy";
const CONTROLS: &str = "/voxforge/param/";
const INPUT: &str = "/voxforge/meter/input";
const OUTPUT: &str = "/voxforge/meter/output";

struct Link {
    socket: UdpSocket,
    peer: SocketAddrV4,
    local: SocketAddr,
    last_meter: Option<Instant>,
}

pub struct Remote {
    peer: String,
    port: u16,
    link: Option<Link>,
    error: String,
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            peer: CONTROLLER.into(),
            port: LISTEN_PORT,
            link: None,
            error: String::new(),
        }
    }
}

fn unit(arg: &OscType) -> Result<f32, String> {
    match arg {
        OscType::Float(x) if (0.0..=1.0).contains(x) => Ok(*x),
        OscType::Int(0) | OscType::Bool(false) => Ok(0.0),
        OscType::Int(1) | OscType::Bool(true) => Ok(1.0),
        _ => Err("Expected a normalized value from 0 to 1.".into()),
    }
}

fn apply(packet: &OscPacket, voices: &[Preset], voice: &mut Preset) -> Result<bool, String> {
    match packet {
        OscPacket::Bundle(bundle) => {
            if (bundle.timetag.seconds, bundle.timetag.fractional) != (0, 1) {
                return Err("Use immediate OSC bundles.".into());
            }
            let mut changed = false;
            for item in &bundle.content {
                changed |= apply(item, voices, voice)?;
            }
            Ok(changed)
        }
        OscPacket::Message(m) if m.addr == XY => {
            let [x, y] = m.args.as_slice() else {
                return Err("The XY pad takes two floats.".into());
            };
            let (x, y) = (unit(x)?, unit(y)?);
            Param::Formant.set_normalized(voice, x);
            Param::Drive.set_normalized(voice, y);
            Ok(true)
        }
        OscPacket::Message(m) if m.addr.starts_with(CONTROLS) => {
            let [position] = m.args.as_slice() else {
                return Err("Voice controls take one normalized value.".into());
            };
            let id = &m.addr[CONTROLS.len()..];
            let param = Param::from_id(id).ok_or_else(|| format!("Unknown OSC control {id}"))?;
            param.set_normalized(voice, unit(position)?);
            Ok(true)
        }
        OscPacket::Message(m) if m.addr.starts_with(VOICES) => {
            let [pressed] = m.args.as_slice() else {
                return Err("Preset buttons take one normalized value.".into());
            };
            if unit(pressed)? == 0.0 {
                return Ok(false);
            }
            let name = &m.addr[VOICES.len()..];
            let preset = voices
                .iter()
                .find(|p| p.name == name)
                .ok_or_else(|| format!("Unknown OSC preset {name}"))?;
            voice.clone_from(preset);
            Ok(true)
        }
        // TouchOSC can emit housekeeping messages such as touch and ping.
        OscPacket::Message(_) => Ok(false),
    }
}

impl Link {
    fn open(peer: SocketAddrV4, port: u16) -> Result<Self, String> {
        let ip = peer.ip();
        if !(ip.is_loopback() || ip.is_private() || ip.is_link_local()) || peer.port() == 0 {
            return Err("Enter a private IPv4 address and nonzero return port.".into());
        }
        let setup = || -> std::io::Result<_> {
            let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
            route.connect(peer)?;
            let local_ip = route.local_addr()?.ip();
            let socket = UdpSocket::bind((local_ip, port))?;
            let local = socket.local_addr()?;
            if local == SocketAddr::V4(peer) {
                return Err(std::io::Error::new(
                    ErrorKind::InvalidInput,
                    "listen and return addresses must differ",
                ));
            }
            socket.set_nonblocking(true)?;
            Ok(Self {
                socket,
                local,
                peer,
                last_meter: None,
            })
        };
        setup().map_err(|e| format!("OSC setup: {e}"))
    }

    fn feedback(&mut self, levels: (f32, f32)) -> Result<(), String> {
        if self
            .last_meter
            .is_some_and(|t| t.elapsed() < METER_INTERVAL)
        {
            return Ok(());
        }
        self.last_meter = Some(Instant::now());
        for (address, level) in [(INPUT, levels.0), (OUTPUT, levels.1)] {
            let packet = OscPacket::Message(OscMessage {
                addr: address.to_owned(),
                args: vec![OscType::Float(level.clamp(0.0, 1.0))],
            });
            let data = rosc::encoder::encode(&packet).map_err(|e| e.to_string())?;
            self.socket
                .send_to(&data, self.peer)
                .map_err(|e| format!("OSC feedback: {e}"))?;
        }
        Ok(())
    }

    fn poll(&mut self, voices: &[Preset], voice: &mut Preset) -> Result<bool, String> {
        let mut data = [0u8; DATAGRAM + 1];
        let mut changed = false;
        for _ in 0..PACKETS_PER_FRAME {
            match self.socket.recv_from(&mut data) {
                Ok((length, source)) if source.ip() == *self.peer.ip() => {
                    if length > DATAGRAM {
                        return Err("OSC packet exceeds the control limit.".into());
                    }
                    let (trailing, packet) = rosc::decoder::decode_udp(&data[..length])
                        .map_err(|e| format!("Invalid OSC packet: {e}"))?;
                    if !trailing.is_empty() {
                        return Err("Unexpected trailing OSC data.".into());
                    }
                    changed |= apply(&packet, voices, voice)?;
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(format!("OSC receive: {e}")),
            }
        }
        Ok(changed)
    }
}

impl Remote {
    pub fn active(&self) -> bool {
        self.link.is_some()
    }

    pub fn tick(&mut self, voices: &[Preset], voice: &mut Preset, levels: (f32, f32)) -> bool {
        let Some(link) = &mut self.link else {
            return false;
        };
        // Commit a complete batch only after validating all of its packets.
        let mut next = voice.clone();
        let result = link.poll(voices, &mut next);
        if let Err(e) = link.feedback(levels) {
            self.error = e;
        }
        match result {
            Ok(true) => {
                *voice = next;
                true
            }
            Ok(false) => false,
            Err(e) => {
                self.error = e;
                false
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        crate::design::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::CollapsingHeader::new("OSC remote")
                .id_salt("remote")
                .show_unindented(ui, |ui| self.settings(ui));
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        if let Some(link) = &self.link {
            ui.label(format!(
                "Listening on {}. Sending meters to {}.",
                link.local, link.peer
            ));
            if ui.button("Disconnect OSC").clicked() {
                self.link = None;
                self.error.clear();
            }
        } else {
            ui.label("Open the VoxForge layout in TouchOSC. Enter the controller’s IPv4 address and receive port.");
            let label = crate::design::caption(ui, "Controller address and receive port");
            ui.add_sized(
                [
                    ui.available_width().min(340.0),
                    crate::design::CONTROL_HEIGHT,
                ],
                egui::TextEdit::singleline(&mut self.peer),
            )
            .labelled_by(label.id);
            ui.horizontal_wrapped(|ui| {
                let label = crate::design::caption(ui, "VoxForge listen port");
                ui.add(egui::DragValue::new(&mut self.port).range(1..=u16::MAX))
                    .labelled_by(label.id);
                if ui.button("Connect OSC").clicked() {
                    let connect = self
                        .peer
                        .trim()
                        .parse()
                        .map_err(|_| String::from("Enter an address such as 192.168.1.50:9001."))
                        .and_then(|p| Link::open(p, self.port));
                    match connect {
                        Ok(link) => {
                            self.link = Some(link);
                            self.error.clear();
                        }
                        Err(e) => self.error = e,
                    }
                }
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(crate::design::ERROR, &self.error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(socket: &UdpSocket, to: SocketAddr, addr: &str, args: Vec<OscType>) {
        let data = rosc::encoder::encode(&OscPacket::Message(OscMessage {
            addr: addr.into(),
            args,
        }))
        .unwrap();
        socket.send_to(&data, to).unwrap();
    }

    #[test]
    fn udp_surface_selects_voice_moves_xy_and_receives_meters() {
        let controller = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        controller
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let SocketAddr::V4(peer) = controller.local_addr().unwrap() else {
            unreachable!()
        };
        let link = Link::open(peer, 0).unwrap();
        let to = link.local;
        let mut surface = Remote {
            link: Some(link),
            ..Remote::default()
        };
        let voices = Preset::all();
        let mut voice = Preset::by_name("robot").expect("factory voice");
        send(
            &controller,
            to,
            "/voxforge/preset/cowboy",
            vec![OscType::Float(1.0)],
        );
        send(
            &controller,
            to,
            XY,
            vec![OscType::Float(0.5), OscType::Float(0.25)],
        );
        send(
            &controller,
            to,
            "/voxforge/param/reverb",
            vec![OscType::Float(0.5)],
        );
        assert!(surface.tick(voices, &mut voice, (0.75, 0.5)));
        assert_eq!(voice.name, "cowboy");
        assert_eq!(
            (voice.formant, voice.distortion, voice.reverb),
            (1.25, 0.25, 0.5)
        );
        let mut data = [0u8; 128];
        for (addr, wanted) in [(INPUT, 0.75), (OUTPUT, 0.5)] {
            let (n, _) = controller.recv_from(&mut data).unwrap();
            let (_, packet) = rosc::decoder::decode_udp(&data[..n]).unwrap();
            assert_eq!(
                packet,
                OscPacket::Message(OscMessage {
                    addr: addr.into(),
                    args: vec![OscType::Float(wanted)]
                })
            );
        }
        send(
            &controller,
            to,
            XY,
            vec![OscType::Float(0.1), OscType::Float(2.0)],
        );
        assert!(!surface.tick(voices, &mut voice, (0.0, 0.0)));
        assert_eq!(voice.formant.to_bits(), 1.25f32.to_bits());
        assert!(surface.error.contains("normalized value"));
        send(
            &controller,
            to,
            "/voxforge/param/nope",
            vec![OscType::Float(0.5)],
        );
        assert!(!surface.tick(voices, &mut voice, (0.0, 0.0)));
        assert!(surface.error.contains("Unknown OSC control"));
    }
}
