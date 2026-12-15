//! The tree below a root port, one device at a time at each depth.

use core::num::NonZeroU8;

use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::hub::{
    HighSpeedPortConnection, HighSpeedPortProgress, HubDescriptor, PortAction, clear_port_enable,
};

use crate::device::{Visit, visit};
use crate::host::{ControllerHost, DEVICES, deadline, is_past, sleep_milliseconds};

/// How long a hub port may take to settle, reset and recover.
const HUB_PORT_TIMEOUT_MILLISECONDS: u64 = 4000;

/// What the walk found.
#[derive(Debug, Clone, Copy, Default)]
pub struct Found {
    pub hubs: usize,
    pub keyboards: usize,
    pub reports: usize,
}

impl Found {
    fn add(&mut self, visit: Visit) {
        if visit.hub.is_some() {
            self.hubs += 1;
        }
        if visit.keyboard {
            self.keyboards += 1;
        }
        self.reports += visit.reports;
    }
}

/// Walk every connected root port of the controller behind `host`.
pub fn walk_controller<H: ControllerHost>(host: &mut H) -> Found {
    let settled = host.settle_ports();
    let maximum = host.maximum_ports();
    println!("usb-host: controller ports {maximum} settled {settled}");
    let mut found = Found::default();
    for port in 1..=maximum {
        if host.is_port_connected(port) {
            walk(host, port, &mut found);
        }
    }
    host.halt();
    println!("usb-host: end");
    found
}

/// A hub being walked, and the port to look at next.
#[derive(Clone, Copy)]
struct Walk {
    hub: HubDescriptor,
    next_port: u8,
}

/// Walk the tree below root port `port`, one device at a time at each depth.
fn walk<H: ControllerHost>(host: &mut H, port: u8, found: &mut Found) {
    println!("usb-host: root-port {port} connected");
    let Some(speed) = enable_root_port(host, port) else {
        return;
    };
    let mut walks: [Option<Walk>; DEVICES] = [None; DEVICES];
    let root = host.root_location(port, speed);
    let mut depth = 0;
    let first = visit(host, 0, &root);
    found.add(first);
    walks[0] = first.hub.map(|hub| Walk { hub, next_port: 1 });
    while let Some(Walk { hub, next_port }) = walks[depth] {
        let Some(here) = host
            .device_location(depth)
            .filter(|_| next_port <= hub.ports())
        else {
            walks[depth] = None;
            host.release(depth);
            if depth == 0 {
                break;
            }
            depth -= 1;
            finish_hub_port(host, depth, walks[depth]);
            continue;
        };
        walks[depth] = Some(Walk {
            hub,
            next_port: next_port + 1,
        });
        let Some(speed) = enable_hub_port(host, depth, next_port) else {
            continue;
        };
        let Some(at) = host.child_location(depth, next_port, speed) else {
            println!(
                "usb-host: device {}.{next_port} refused: too deep",
                here.path
            );
            finish_hub_port(host, depth, walks[depth]);
            continue;
        };
        let next = visit(host, depth + 1, &at);
        found.add(next);
        walks[depth + 1] = next.hub.map(|hub| Walk { hub, next_port: 1 });
        if walks[depth + 1].is_some() {
            depth += 1;
        } else {
            host.release(depth + 1);
            finish_hub_port(host, depth, walks[depth]);
        }
    }
    host.release(0);
    host.disable_root_port(port);
}

/// Disable the hub port last looked at, so its device's address can be given to another.
fn finish_hub_port<H: ControllerHost>(host: &mut H, depth: usize, walk: Option<Walk>) {
    if let Some(port) = walk.and_then(|w| NonZeroU8::new(w.next_port - 1)) {
        let _ = host.transfer(depth, clear_port_enable(port));
    }
}

/// Reset root port `port` unless it is enabled already, as a `SuperSpeed` one is.
fn enable_root_port<H: ControllerHost>(host: &H, port: u8) -> Option<Speed> {
    match host.reset_root_port(port) {
        Ok(speed) => Some(speed),
        Err(failure) => {
            println!("usb-host: root-port {port} refused: {failure:?}");
            None
        }
    }
}

/// Run the host crate's port plan on port `number` of the hub at `depth`.
fn enable_hub_port<H: ControllerHost>(host: &mut H, depth: usize, number: u8) -> Option<Speed> {
    let path = host.device_location(depth)?.path;
    let mut plan = HighSpeedPortConnection::new(NonZeroU8::new(number)?);
    let end = deadline(HUB_PORT_TIMEOUT_MILLISECONDS);
    let mut last = [0u8; 4];
    loop {
        if is_past(end) {
            println!("usb-host: hub-port {path} port {number} refused: timed out");
            return None;
        }
        let moved = match plan.action() {
            PortAction::Wait { milliseconds } => {
                sleep_milliseconds(u64::from(milliseconds));
                0
            }
            PortAction::Request(setup) => match host.transfer(depth, setup) {
                Ok(moved) => moved,
                Err(f) => {
                    println!("usb-host: hub-port {path} port {number} refused: {f:?}");
                    return None;
                }
            },
        };
        let reply = host.control_buffer(moved);
        if let Ok(status) = <[u8; 4]>::try_from(reply)
            && status != last
        {
            last = status;
            println!("usb-host: hub-port {path} port {number} status {status:02x?}");
        }
        match plan.advance(reply) {
            Ok(HighSpeedPortProgress::Continue(next)) => plan = next,
            Ok(HighSpeedPortProgress::Enabled { speed }) => {
                println!("usb-host: hub-port {path} port {number} enabled {speed:?}");
                return Some(speed);
            }
            Ok(other) => {
                println!("usb-host: hub-port {path} port {number} {other:?}");
                return None;
            }
            Err(refusal) => {
                println!("usb-host: hub-port {path} port {number} refused: {refusal:?}");
                return None;
            }
        }
    }
}
