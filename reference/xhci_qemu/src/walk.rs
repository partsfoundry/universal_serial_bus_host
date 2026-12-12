//! The tree below a root port, one device at a time at each depth.

use core::num::NonZeroU8;

use extensible_host_controller_interface::context::SlotContext;
use extensible_host_controller_interface::{PortNumber, PortSpeed, context, port};
use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::hub::{
    HubDescriptor, PortAction, PortConnection, PortProgress, clear_port_enable,
};

use crate::controller::{CONTROL_BUFFER, Host, deadline, is_past, ports, sleep_milliseconds};
use crate::device::{DEVICES, Visit, visit};

/// How long a hub port may take to settle, reset and recover.
const HUB_PORT_TIMEOUT_MILLISECONDS: u64 = 4000;

/// USB 2.0 section 7.1.7.5's reset recovery time, for a root port.
const RESET_RECOVERY_MILLISECONDS: u64 = 10;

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

/// Walk every connected root port.
pub fn walk_controller(host: &mut Host) -> Found {
    let settled = host.settle_ports();
    let maximum = host.capabilities.maximum_ports();
    println!("usb-host: controller ports {maximum} settled {settled}");
    let mut found = Found::default();
    for port in ports(maximum) {
        if host.port_status(port) & port::CONNECTED != 0 {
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
fn walk(host: &mut Host, port: PortNumber, found: &mut Found) {
    let status = host.port_status(port);
    println!("usb-host: root-port {} status {status:#010x}", port.get());
    let Some(speed) = enable_root_port(host, port) else {
        return;
    };
    let mut walks: [Option<Walk>; DEVICES] = [None; DEVICES];
    let root = SlotContext::on_root_port(speed, port, context::endpoint_index(0));
    let mut depth = 0;
    let first = visit(host, 0, root);
    found.add(first);
    walks[0] = first.hub.map(|hub| Walk { hub, next_port: 1 });
    while let Some(Walk { hub, next_port }) = walks[depth] {
        let here = host.devices[depth];
        let Some(here) = here.filter(|_| next_port <= hub.ports()) else {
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
        let Some(at) =
            here.context
                .behind_hub(here.slot, next_port, speed, context::endpoint_index(0))
        else {
            println!(
                "usb-host: device {}.{next_port} refused: too deep",
                here.path()
            );
            finish_hub_port(host, depth, walks[depth]);
            continue;
        };
        let next = visit(host, depth + 1, at);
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
    // The controller may give a later device this one's address, so a USB 2 device stops listening.
    if !context::is_superspeed(speed) {
        host.set_port(port, port::ENABLED);
    }
}

/// Disable the hub port last looked at, so its device's address can be given to another.
fn finish_hub_port(host: &mut Host, depth: usize, walk: Option<Walk>) {
    if let Some(port) = walk.and_then(|w| NonZeroU8::new(w.next_port - 1)) {
        let _ = host.transfer(depth, clear_port_enable(port));
    }
}

/// Reset root port `port` unless it is enabled already, as a `SuperSpeed` one is.
fn enable_root_port(host: &Host, port: PortNumber) -> Option<PortSpeed> {
    host.set_port(port, host.port_status(port) & port::CHANGES);
    if host.port_status(port) & port::ENABLED == 0 {
        host.set_port(port, port::RESET);
        let end = deadline(port::RESET_TIMEOUT_MILLISECONDS);
        while host.port_status(port) & port::RESET_CHANGE == 0 {
            if is_past(end) {
                println!(
                    "usb-host: root-port {} refused: reset timed out",
                    port.get()
                );
                return None;
            }
            core::hint::spin_loop();
        }
        host.set_port(port, port::RESET_CHANGE);
        sleep_milliseconds(RESET_RECOVERY_MILLISECONDS);
    }
    let status = host.port_status(port);
    if status & port::ENABLED == 0 {
        println!(
            "usb-host: root-port {} refused: not enabled {status:#010x}",
            port.get()
        );
        return None;
    }
    port::speed_of(status)
}

/// Run the host crate's port plan on port `number` of the hub at `depth`.
fn enable_hub_port(host: &mut Host, depth: usize, number: u8) -> Option<PortSpeed> {
    let path = host.devices[depth]?.path();
    let mut plan = PortConnection::new(NonZeroU8::new(number)?);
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
        let reply = host.buffer(CONTROL_BUFFER * crate::memory::PAGE_BYTES, moved);
        if let Ok(status) = <[u8; 4]>::try_from(reply)
            && status != last
        {
            last = status;
            println!("usb-host: hub-port {path} port {number} status {status:02x?}");
        }
        match plan.advance(reply) {
            Ok(PortProgress::Continue(next)) => plan = next,
            Ok(PortProgress::Enabled { speed }) => {
                println!("usb-host: hub-port {path} port {number} enabled {speed:?}");
                return match speed {
                    Speed::Full => Some(PortSpeed::FULL),
                    Speed::Low => Some(PortSpeed::LOW),
                    Speed::High => Some(PortSpeed::HIGH),
                    _ => None,
                };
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
