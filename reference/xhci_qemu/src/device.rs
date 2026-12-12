//! One device: its enumeration, what the host crate finds in it, and the exchange that follows.
//!
//! The enumeration is the crate's plan, [Enumeration], driven one step at a time. An Extensible Host
//! Controller Interface (xHCI) sends `SET_ADDRESS` itself inside its Address Device command, so the
//! plan's address step becomes that command and [`Enumeration::note_bus_address_assigned`] reports
//! the address the controller chose.

use core::fmt;

use extensible_host_controller_interface::context::{
    self, EndpointType, Hub, SlotContext, TransactionTranslatorThinkTime,
};
use extensible_host_controller_interface::{PortSpeed, port};
use universal_serial_bus_host::boot_keyboard::{
    BootKeyboard, BootReport, changes, find_boot_keyboard, set_boot_protocol, set_idle_forever,
};
use universal_serial_bus_host::descriptor::{
    self, CONFIGURATION, ConfigurationHeader, DeviceDescriptor, Speed,
};
use universal_serial_bus_host::device_state::BusAddress;
use universal_serial_bus_host::enumeration::{Enumeration, EnumerationProgress, EnumerationStep};
use universal_serial_bus_host::hub::{
    HubDescriptor, MAXIMUM_HUB_DESCRIPTOR_BYTES, find_hub, get_hub_descriptor, power_on_all_ports,
};
use universal_serial_bus_host::request::SetupPacket;

use crate::controller::{
    CONTROL_BUFFER, Endpoint, Fail, Host, MAXIMUM_DEVICES, REPORT_BUFFERS, deadline, is_past,
    sleep_milliseconds,
};

/// The address the plan starts from; [`Enumeration::note_bus_address_assigned`] replaces it with the
/// controller's.
const PLACEHOLDER_BUS_ADDRESS: BusAddress = BusAddress::new(1).expect("1 is in 1 to 127");

/// USB 2.0 section 9.2.6.3: a device takes two milliseconds to answer at its address; this allows
/// ten, as Linux does.
const BUS_ADDRESS_RECOVERY_MILLISECONDS: u64 = 10;

/// How long a keyboard is listened to, and the most reports taken from it.
const WINDOW_MILLISECONDS: u64 = 10_000;
const WINDOW_REPORTS: usize = 32;

/// The most one report is read into.
const MAXIMUM_REPORT_BYTES: u16 = 64;

/// Where a keyboard's reports land, past the device pages.
const REPORT_OFFSET: u64 = REPORT_BUFFERS * crate::memory::PAGE_BYTES;

/// Where a device is: its root port first, then each hub port on the way down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Path {
    pub root_port: u8,
    pub route: u32,
}

impl fmt::Display for Path {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.root_port)?;
        let mut route = self.route;
        for _ in 0..5 {
            let tier = route & 0xf;
            if tier == 0 {
                break;
            }
            write!(formatter, ".{tier}")?;
            route >>= 4;
        }
        Ok(())
    }
}

/// Where the device with slot context `at` is.
pub fn path_of(at: &SlotContext) -> Path {
    Path {
        root_port: at.root_hub_port.get(),
        route: at.route.get(),
    }
}

/// What one visit found.
#[derive(Debug, Clone, Copy, Default)]
pub struct Visit {
    pub hub: Option<HubDescriptor>,
    pub keyboard: bool,
    pub reports: usize,
}

/// **Do everything to the device at `at`**, in slot `d`. A hub ready to be descended is returned,
/// with its ports powered.
pub fn visit(host: &mut Host, d: usize, at: SlotContext) -> Visit {
    let path = path_of(&at);
    println!(
        "usb-host: device {path} speed {} controller-port {}",
        port::speed_name(at.speed),
        at.root_hub_port.get()
    );
    if enumerate(host, d, at).is_none() {
        println!("usb-host: device {path} skipped");
        return Visit::default();
    }
    let Some((configuration_value, keyboard, hub)) = find_classes(host, d, path) else {
        return Visit::default();
    };
    if let Err(f) = host.transfer(d, SetupPacket::set_configuration(configuration_value)) {
        println!("usb-host: {path} set_configuration refused {f:?}");
        return Visit::default();
    }
    let reports = match keyboard {
        Some(keyboard) => keyboard_exchange(host, d, path, keyboard),
        None => 0,
    };
    let hub = hub.and_then(|hub| configure_hub(host, d, path, hub));
    Visit {
        hub,
        keyboard: keyboard.is_some(),
        reports,
    }
}

/// Run the host crate's plan, strings included. The device descriptor, if the plan got as far as it.
fn enumerate(host: &mut Host, d: usize, at: SlotContext) -> Option<DeviceDescriptor> {
    let path = path_of(&at);
    let mut plan = Enumeration::new(bus_speed(at.speed)?, PLACEHOLDER_BUS_ADDRESS).with_strings();
    let packet = plan.transfer().maximum_packet_size_bytes;
    match host.take_slot(d, at, packet) {
        Ok(slot) => println!("usb-host: slot {path} {}", slot.get()),
        Err(f) => {
            println!("usb-host: slot {path} refused {f:?}");
            return None;
        }
    }
    let mut device = None;
    loop {
        let step = plan.step();
        let transfer = plan.transfer();
        if step == EnumerationStep::SetBusAddress {
            match host.assign_bus_address(d, transfer.maximum_packet_size_bytes) {
                Ok(address) => {
                    println!(
                        "usb-host: address {path} {address} control-packet {}",
                        transfer.maximum_packet_size_bytes
                    );
                    sleep_milliseconds(BUS_ADDRESS_RECOVERY_MILLISECONDS);
                    plan = plan.note_bus_address_assigned(BusAddress::new(address)?)?;
                    continue;
                }
                Err(f) => {
                    println!("usb-host: address {path} refused {f:?}");
                    return None;
                }
            }
        }
        let moved = match host.transfer(d, transfer.setup_packet) {
            Ok(moved) => moved,
            Err(f) => {
                println!("usb-host: enumeration {path} {step:?} failed {f:?}");
                return device;
            }
        };
        let bytes = host.buffer(CONTROL_BUFFER * crate::memory::PAGE_BYTES, moved);
        if step == EnumerationStep::ReadDeviceDescriptor {
            device = DeviceDescriptor::parse(bytes).ok();
        }
        match plan.advance(bytes) {
            Ok(EnumerationProgress::Continue(next)) => plan = next,
            Ok(EnumerationProgress::Enumerated(enumerated)) => {
                println!(
                    "usb-host: enumeration {path} ok vendor {:04x} product {:04x}",
                    enumerated.device_descriptor().vendor(),
                    enumerated.device_descriptor().product()
                );
                return Some(enumerated.device_descriptor());
            }
            Err(refusal) => {
                println!("usb-host: enumeration {path} refused {refusal}");
                return device;
            }
        }
    }
}

/// The host crate's name for a root port's speed.
fn bus_speed(speed: PortSpeed) -> Option<Speed> {
    match speed {
        PortSpeed::LOW => Some(Speed::Low),
        PortSpeed::FULL => Some(Speed::Full),
        PortSpeed::HIGH => Some(Speed::High),
        _ if context::is_superspeed(speed) => Some(Speed::Super),
        _ => None,
    }
}

/// Read configuration 0 and run the two find functions the reference drives.
fn find_classes(
    host: &mut Host,
    d: usize,
    path: Path,
) -> Option<(
    u8,
    Option<BootKeyboard>,
    Option<universal_serial_bus_host::hub::Hub>,
)> {
    let header_length = descriptor::CONFIGURATION_HEADER_BYTES as u16;
    let moved = host
        .transfer(
            d,
            SetupPacket::get_descriptor(CONFIGURATION, 0, header_length),
        )
        .ok()?;
    let header =
        ConfigurationHeader::parse(host.buffer(CONTROL_BUFFER * crate::memory::PAGE_BYTES, moved))
            .ok()?;
    let total = header.total_length().min(crate::memory::PAGE_BYTES as u16);
    let moved = host
        .transfer(d, SetupPacket::get_descriptor(CONFIGURATION, 0, total))
        .ok()?;
    let bytes = host.buffer(CONTROL_BUFFER * crate::memory::PAGE_BYTES, moved);
    let keyboard = match find_boot_keyboard(bytes) {
        Ok(keyboard) => {
            println!(
                "usb-host: {path} find_boot_keyboard interface {} endpoint {:#04x}",
                keyboard.interface(),
                keyboard.endpoint()
            );
            Some(keyboard)
        }
        Err(refusal) => {
            println!("usb-host: {path} find_boot_keyboard refused {refusal:?}");
            None
        }
    };
    let hub = match find_hub(bytes) {
        Ok(hub) => {
            println!(
                "usb-host: {path} find_hub interface {} endpoint {:#04x}",
                hub.interface(),
                hub.endpoint()
            );
            Some(hub)
        }
        Err(refusal) => {
            println!("usb-host: {path} find_hub refused {refusal:?}");
            None
        }
    };
    Some((header.value(), keyboard, hub))
}

/// Configure the keyboard and listen for reports. How many reports arrived.
fn keyboard_exchange(host: &mut Host, d: usize, path: Path, keyboard: BootKeyboard) -> usize {
    let set = host.transfer(d, set_boot_protocol(keyboard.interface()));
    println!("usb-host: {path} set_protocol {set:?}");
    let set = host.transfer(d, set_idle_forever(keyboard.interface()));
    println!("usb-host: {path} set_idle {set:?}");
    let endpoint = Endpoint {
        endpoint_number_and_direction: keyboard.endpoint(),
        kind: EndpointType::InterruptIn,
        packet_size_bytes: keyboard.maximum_packet_size_bytes(),
        interval: keyboard.interval(),
    };
    let mut pipe = match host.open(d, [endpoint]) {
        Ok([pipe]) => pipe,
        Err(f) => {
            println!("usb-host: {path} keyboard open refused {f:?}");
            return 0;
        }
    };
    println!("usb-host: keyboard {path} window open: press a key");
    let length = usize::from(
        keyboard
            .maximum_packet_size_bytes()
            .min(MAXIMUM_REPORT_BYTES),
    );
    let end = deadline(WINDOW_MILLISECONDS);
    let mut count = 0;
    let mut last = BootReport::RELEASED;
    while count < WINDOW_REPORTS && !is_past(end) {
        match host.receive(d, &mut pipe, REPORT_OFFSET, length, WINDOW_MILLISECONDS) {
            Ok(moved) => {
                count += 1;
                let bytes = host.buffer(REPORT_OFFSET, moved);
                match BootReport::parse(bytes) {
                    Some(report) => {
                        println!("usb-host: keyboard {path} report {report:?}");
                        for change in changes(&last, &report) {
                            println!(
                                "usb-host: keyboard {path} key {:#04x} {:?}",
                                change.usage(),
                                change.action()
                            );
                        }
                        last = report;
                    }
                    None => println!("usb-host: keyboard {path} report refused"),
                }
            }
            Err(Fail::Timeout) => break,
            Err(f) => {
                println!("usb-host: keyboard {path} report failed {f:?}");
                break;
            }
        }
    }
    println!("usb-host: keyboard {path} window closed reports {count}");
    count
}

/// Read a hub's descriptor, tell the controller, and power its ports (USB 2.0 section 11.12).
fn configure_hub(
    host: &mut Host,
    d: usize,
    path: Path,
    hub: universal_serial_bus_host::hub::Hub,
) -> Option<HubDescriptor> {
    println!("usb-host: hub {path} protocol {}", hub.protocol());
    let moved = host
        .transfer(d, get_hub_descriptor(MAXIMUM_HUB_DESCRIPTOR_BYTES))
        .ok()?;
    let descriptor =
        HubDescriptor::parse(host.buffer(CONTROL_BUFFER * crate::memory::PAGE_BYTES, moved))
            .ok()?;
    println!(
        "usb-host: hub {path} ports {} power-good-milliseconds {}",
        descriptor.ports(),
        descriptor.power_on_to_power_good_milliseconds()
    );
    let told = host.set_hub(
        d,
        Hub {
            ports: descriptor.ports(),
            multiple_transaction_translators: false,
            think_time: TransactionTranslatorThinkTime::from_bit_times(
                descriptor.transaction_translator_think_time_bit_times(),
            )
            .unwrap_or(TransactionTranslatorThinkTime::ThirtyTwoBitTimes),
        },
    );
    if let Err(f) = told {
        println!("usb-host: hub {path} configure refused {f:?}");
        return None;
    }
    for setup in power_on_all_ports(&descriptor) {
        if let Err(f) = host.transfer(d, setup) {
            println!(
                "usb-host: hub {path} power port {} failed {f:?}",
                setup.index
            );
        }
    }
    sleep_milliseconds(u64::from(descriptor.power_on_to_power_good_milliseconds()));
    Some(descriptor)
}

/// The maximum number of devices the walk holds at once.
pub const DEVICES: usize = MAXIMUM_DEVICES as usize;
