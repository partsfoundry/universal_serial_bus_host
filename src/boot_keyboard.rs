//! **The boot keyboard, the first device class module** (Human Interface Device (HID) class
//! definition 1.11 sections 4 and 7.2 and Appendix B.1, HID Usage Tables 1.5 section 10).
//!
//! A boot keyboard is an interface of class 3 (human interface device), subclass 1 (boot) and
//! protocol 1 (keyboard). This module holds everything that is about that class and not about USB
//! chapter 9: [`find_boot_keyboard`](crate::boot_keyboard::find_boot_keyboard) matches the interface on the chapter 9
//! [`ConfigurationWalk`](crate::descriptor::ConfigurationWalk), [`set_boot_protocol`](crate::boot_keyboard::set_boot_protocol) and [`set_idle_forever`](crate::boot_keyboard::set_idle_forever) build the two class
//! requests a host sends it at the start, [`set_lights`](crate::boot_keyboard::set_lights) and [`Lights`](crate::boot_keyboard::Lights) build the request that sets
//! its lights and the report that request carries, and [`BootReport`](crate::boot_keyboard::BootReport) and [`changes`](crate::boot_keyboard::changes) read what it
//! sends back.
//!
//! A boot keyboard does not send key events. It sends its **state**: eight bytes, the modifier
//! keys as a bitmap in byte 0, a reserved byte, then up to six usage ids for the other keys held
//! down, in no promised order. So a keystroke is a *difference* between two reports, and
//! [`changes`](crate::boot_keyboard::changes) computes it, as HID usages (the modifiers as 0xe0 to 0xe7).

use crate::descriptor::{
    ConfigurationWalk, DescriptorError, InterfaceDescriptor, TransferType, WalkedDescriptor,
};
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};

/// The human interface device interface class (HID 1.11 section 4.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "HID")]
pub const CLASS_HUMAN_INTERFACE_DEVICE: u8 = 3;
/// The boot interface subclass (HID 1.11 section 4.2): the device promises the fixed boot report.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SUBCLASS_BOOT: u8 = 1;
/// The boot keyboard protocol (HID 1.11 section 4.3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PROTOCOL_KEYBOARD: u8 = 1;

/// The class request `SET_REPORT` (HID 1.11 section 7.2.2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_REPORT: u8 = 0x09;
/// The class request `SET_IDLE` (HID 1.11 section 7.2.4).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_IDLE: u8 = 0x0a;
/// The class request `SET_PROTOCOL` (HID 1.11 section 7.2.6).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_PROTOCOL: u8 = 0x0b;
/// `SET_PROTOCOL`'s value for the boot protocol (report protocol is 1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const BOOT_PROTOCOL: u16 = 0;

/// **Why no boot keyboard was found.** Each names the fact a person at the bench needs, because "the
/// keyboard does not work" is the report a driver would otherwise produce for all of them.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BootKeyboardError {
    /// The configuration itself was refused, before a keyboard endpoint was found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The configuration has no interface of class 3, subclass 1, protocol 1 at alternate setting
    /// 0. The device is not a keyboard, is one that does not offer the boot protocol, or offers it
    /// only at another alternate setting, which `SET_CONFIGURATION` does not select.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoBootKeyboard,
    /// A boot keyboard interface with no interrupt `IN` endpoint, which no conforming keyboard sends.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoInterruptIn {
        /// The interface that had none.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// The interrupt endpoint's packets are smaller than one eight-byte boot report, so a report
    /// would arrive in pieces this driver does not reassemble.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    PacketTooSmall {
        /// What the endpoint descriptor declared.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        maximum_packet_size_bytes: u16,
    },
}

impl From<DescriptorError> for BootKeyboardError {
    /// The configuration's own refusal, as [`BootKeyboardError::Descriptor`].
    fn from(refusal: DescriptorError) -> BootKeyboardError {
        BootKeyboardError::Descriptor(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries, so a caller
/// can print the refusal on its own or after its own context. A refused configuration prints as
/// its [`DescriptorError`] does.
impl core::fmt::Display for BootKeyboardError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NoBootKeyboard => f.write_str("no boot keyboard interface in the configuration"),
            Self::NoInterruptIn { interface } => write!(
                f,
                "boot keyboard interface {interface} has no interrupt in endpoint"
            ),
            Self::PacketTooSmall {
                maximum_packet_size_bytes,
            } => write!(
                f,
                "interrupt endpoint packets of {maximum_packet_size_bytes} bytes cannot hold an \
                 eight-byte boot report"
            ),
        }
    }
}

/// A refused configuration prints as its own refusal, so `source` is `None` for every variant
/// and the message is not printed twice.
impl core::error::Error for BootKeyboardError {}

/// **A keyboard that speaks the boot protocol, and where its reports arrive.** Everything the
/// driver needs to configure the device and the host controller's endpoint, and nothing else.
/// Only [`find_boot_keyboard`] builds one, so every value describes an endpoint a device sent, and
/// its fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct BootKeyboard {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    configuration: u8,
    /// The interface number, for the class requests `SET_PROTOCOL` and `SET_IDLE`.
    interface: u8,
    /// The interrupt `IN` endpoint's number and direction (`0x81` for endpoint 1 `IN`). The
    /// specification's reserved bits 6:4 of `bEndpointAddress` are cleared.
    endpoint: u8,
    /// The endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0); at least 8, or the walk
    /// refused it.
    maximum_packet_size_bytes: u16,
    /// `bInterval` as the device sent it. What it means depends on the speed, which is the host
    /// controller driver's business.
    interval: u8,
}

impl BootKeyboard {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// The interface number, for the class requests `SET_PROTOCOL` and `SET_IDLE`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// The interrupt `IN` endpoint's number and direction (`0x81` for endpoint 1 `IN`). The
    /// specification's reserved bits 6:4 of `bEndpointAddress` are cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn endpoint(&self) -> u8 {
        self.endpoint
    }

    /// The endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0); at least 8, or the walk
    /// refused it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn maximum_packet_size_bytes(&self) -> u16 {
        self.maximum_packet_size_bytes
    }

    /// `bInterval` as the device sent it. What it means depends on the speed, which is the host
    /// controller driver's business.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interval(&self) -> u8 {
        self.interval
    }
}

/// Whether `interface` is a boot keyboard at alternate setting 0, the one `SET_CONFIGURATION`
/// selects.
fn is_boot_keyboard(interface: &InterfaceDescriptor) -> bool {
    interface.alternate_setting() == 0
        && interface.class() == CLASS_HUMAN_INTERFACE_DEVICE
        && interface.subclass() == SUBCLASS_BOOT
        && interface.protocol() == PROTOCOL_KEYBOARD
}

/// **Find the boot keyboard in a configuration**: the first endpoint, in the order the device sent
/// them, that is interrupt `IN`, numbered above 0, at least eight bytes wide, and beneath an
/// interface of class 3, subclass 1, protocol 1 at alternate setting 0.
///
/// A boot keyboard interface with no such endpoint, or only a narrower one, is passed over for a
/// later boot keyboard interface that has one, and within one interface a narrow endpoint yields
/// to a wide one after it. An interface at another alternate setting is not read, since
/// `SET_CONFIGURATION` selects alternate setting 0. The walk is [`ConfigurationWalk`], which
/// pairs each endpoint with its interface. It answers at the first keyboard endpoint, so a later
/// defect, common in cheap devices, is never read.
///
/// # Errors
///
/// [`BootKeyboardError::Descriptor`] for what [`ConfigurationWalk`] refuses (`Truncated`,
/// `NotThatDescriptor`, `Incomplete`, or `Malformed` before a keyboard endpoint). With none found:
/// [`BootKeyboardError::PacketTooSmall`] if one was too narrow, else
/// [`BootKeyboardError::NoInterruptIn`] if a boot keyboard interface had no interrupt `IN`
/// endpoint, else [`BootKeyboardError::NoBootKeyboard`].
///
/// # Examples
///
/// A boot keyboard's configuration as QEMU's `usb-kbd` reports it, trimmed to what matters:
/// ```
/// use universal_serial_bus_host::boot_keyboard::{BootKeyboardError, find_boot_keyboard};
///
/// # fn main() -> Result<(), BootKeyboardError> {
/// let configuration = [
///     9, 2, 34, 0, 1, 1, 0, 0xa0, 50, // configuration 1, 34 bytes, one interface
///     9, 4, 0, 0, 1, 3, 1, 1, 0, // interface 0: HID, boot, keyboard, one endpoint
///     9, 0x21, 0x11, 1, 0, 1, 0x22, 63, 0, // the HID descriptor, which the walk skips
///     7, 5, 0x81, 3, 8, 0, 10, // endpoint 1 `IN`, interrupt, 8 bytes, every 10 frames
/// ];
/// let keyboard = find_boot_keyboard(&configuration)?;
/// assert_eq!((keyboard.configuration_value(), keyboard.interface(), keyboard.endpoint()), (1, 0, 0x81));
/// assert_eq!((keyboard.maximum_packet_size_bytes(), keyboard.interval()), (8, 10));
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find_boot_keyboard(configuration: &[u8]) -> Result<BootKeyboard, BootKeyboardError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let header = walk.header();

    // The interface currently being read, when it is a boot keyboard: its number. `None` while
    // the walk is inside some other interface.
    let mut candidate: Option<u8> = None;
    // The last boot keyboard interface that ended with no interrupt IN, for the refusal.
    let mut without_endpoint: Option<u8> = None;
    // An endpoint refused for its packet size, for the refusal, if nothing better turns up.
    let mut too_small: Option<u16> = None;

    for descriptor in walk {
        match descriptor? {
            WalkedDescriptor::Interface(interface) => {
                if let Some(number) = candidate {
                    without_endpoint = Some(number);
                }
                candidate = is_boot_keyboard(&interface).then_some(interface.number());
            }
            // An interrupt `IN` endpoint, numbered above 0, of a boot keyboard interface.
            WalkedDescriptor::Endpoint {
                interface_descriptor: interface,
                endpoint_descriptor: endpoint,
                ..
            } if is_boot_keyboard(&interface)
                && endpoint.transfer_type() == TransferType::Interrupt
                && endpoint.direction() == Direction::DeviceToHost
                && endpoint.number() != 0 =>
            {
                if endpoint.maximum_packet_size_bytes() < REPORT_BYTES as u16 {
                    too_small = Some(endpoint.maximum_packet_size_bytes());
                } else {
                    return Ok(BootKeyboard {
                        configuration: header.configuration_value(),
                        interface: interface.number(),
                        endpoint: endpoint.number_and_direction(),
                        maximum_packet_size_bytes: endpoint.maximum_packet_size_bytes(),
                        interval: endpoint.interval(),
                    });
                }
            }
            // Any other endpoint, the HID class descriptor, string and vendor descriptors,
            // interface associations, `SuperSpeed` companions: none of them changes which endpoint
            // the reports arrive on.
            _ => {}
        }
    }
    if let Some(maximum_packet_size_bytes) = too_small {
        return Err(BootKeyboardError::PacketTooSmall {
            maximum_packet_size_bytes,
        });
    }
    match candidate.or(without_endpoint) {
        Some(interface) => Err(BootKeyboardError::NoInterruptIn { interface }),
        None => Err(BootKeyboardError::NoBootKeyboard),
    }
}

/// The `bmRequestType` of every class request here: host to device, class, to an interface.
const TO_INTERFACE: RequestType = RequestType::new(
    Direction::HostToDevice,
    RequestKind::Class,
    Recipient::Interface,
);

/// **`SET_PROTOCOL` to the boot protocol, on `interface`.** HID 1.11 section 7.2.6 says a host
/// should send it rather than assume the protocol, because every device starts in report
/// protocol. Some keyboards stall it and send boot reports anyway, so a host may go on after a
/// stall here; whether it does is the host's choice, and this crate only builds the packet.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::boot_keyboard::set_boot_protocol;
///
/// assert_eq!(set_boot_protocol(0).to_le_bytes(), [0x21, 0x0b, 0, 0, 0, 0, 0, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const fn set_boot_protocol(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: TO_INTERFACE,
        request: SET_PROTOCOL,
        value: BOOT_PROTOCOL,
        index: interface as u16,
        length_bytes: 0,
    }
}

/// **`SET_IDLE` with a duration of zero on `interface`**, for every report (report id 0): the
/// device reports only when something changes. HID 1.11 section 7.2.4 calls a duration of zero
/// indefinite, and recommends that a keyboard start at 500 milliseconds, so a device left at
/// its default resends its unchanged report every 500 milliseconds while a key is held. A host
/// that times key repeat itself (Appendix F.4) gains nothing from those reports: [`changes`]
/// finds no change in them. This request stops them.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::boot_keyboard::set_idle_forever;
///
/// assert_eq!(set_idle_forever(1).to_le_bytes(), [0x21, 0x0a, 0, 0, 1, 0, 0, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const fn set_idle_forever(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: TO_INTERFACE,
        request: SET_IDLE,
        value: 0,
        index: interface as u16,
        length_bytes: 0,
    }
}

/// The report type of an output report, the high byte of `SET_REPORT`'s `wValue` (HID 1.11 section
/// 7.2.1, which section 7.2.2 refers to).
const OUTPUT_REPORT: u16 = 2;

/// How many bytes the boot keyboard's output report holds (HID 1.11 Appendix B.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const LIGHTS_BYTES: usize = 1;

/// **Which of a boot keyboard's five lights are lit**: its output report (HID 1.11 Appendix B.1).
/// Each field is `true` to light one. [`Lights::default`] lights none. A report sets all five at
/// once, so a caller keeps the state of each and sends the whole.
///
/// The crate keeps no lock state: which locks are on is the caller's, and so is what they do to a
/// key.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::boot_keyboard::Lights;
///
/// let lights = Lights { caps_lock: true, ..Lights::default() };
/// assert_eq!(lights.to_le_bytes(), [0x02]);
/// assert_eq!(Lights::default().to_le_bytes(), [0x00]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[doc(alias = "LED")]
pub struct Lights {
    /// **Num Lock** (`num_lock`, a light, usage 0x01, HID Usage Tables 1.5 section 11): bit 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "number_lock")]
    pub num_lock: bool,
    /// **Caps Lock** (`caps_lock`, a light, usage 0x02, HID Usage Tables 1.5 section 11): bit 1.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "capitals_lock")]
    pub caps_lock: bool,
    /// Scroll Lock, bit 2.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub scroll_lock: bool,
    /// Compose, bit 3.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub compose: bool,
    /// Kana, bit 4.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub kana: bool,
}

impl Lights {
    /// The data stage of [`set_lights`]: one bit per light, and the three bits Appendix B.1 leaves
    /// constant, zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::boot_keyboard::Lights;
    ///
    /// let lights = Lights { num_lock: true, kana: true, ..Lights::default() };
    /// assert_eq!(lights.to_le_bytes(), [0x11]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn to_le_bytes(self) -> [u8; LIGHTS_BYTES] {
        [(self.num_lock as u8)
            | ((self.caps_lock as u8) << 1)
            | ((self.scroll_lock as u8) << 2)
            | ((self.compose as u8) << 3)
            | ((self.kana as u8) << 4)]
    }
}

/// **`SET_REPORT` of the output report on `interface`**, with report id 0 (HID 1.11 section 7.2.2):
/// its data stage is the one byte of [`Lights::to_le_bytes`]. A keyboard may stall it, or take it
/// and light nothing, and goes on sending reports either way; whether the host goes on after a
/// stall is the host's choice. A stall of a request ends at the next one (USB 2.0 section 8.5.3.4).
///
/// The request goes over the control pipe. A keyboard that declares an interrupt `OUT` endpoint
/// takes its output report there instead (HID 1.11 section 4.4), and [`find_boot_keyboard`] reports
/// no such endpoint.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::boot_keyboard::set_lights;
///
/// assert_eq!(set_lights(0).to_le_bytes(), [0x21, 0x09, 0x00, 0x02, 0, 0, 1, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_REPORT")]
#[doc(alias = "LED")]
pub const fn set_lights(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: TO_INTERFACE,
        request: SET_REPORT,
        value: OUTPUT_REPORT << 8,
        index: interface as u16,
        length_bytes: LIGHTS_BYTES as u16,
    }
}

/// How many bytes a boot report holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const REPORT_BYTES: usize = 8;

/// The usage id a keyboard puts in every key slot when more keys are held than it can report
/// (`ErrorRollOver`, Usage Tables section 10). A report carrying it describes no real state.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "ErrorRollOver")]
pub const ERROR_ROLL_OVER: u8 = 0x01;

/// The usage id of the first modifier key, left control; the eight modifiers are usages 0xe0 to
/// 0xe7, in the bit order of byte 0 of a report.
const FIRST_MODIFIER_USAGE: u8 = 0xe0;

/// **One boot report**: the modifier bitmap and the six key slots. Its fields are private, so every
/// value is one [`BootReport::parse`] would accept: no key slot holds an error usage.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BootReport {
    /// Byte 0: one bit per modifier key, in the order of usages 0xe0 to 0xe7.
    modifiers: u8,
    /// Bytes 2..8: usage ids of the keys held, zero for an empty slot.
    keys: [u8; 6],
}

impl BootReport {
    /// Nothing held: the state before the first report.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const RELEASED: BootReport = BootReport {
        modifiers: 0,
        keys: [0; 6],
    };

    /// Parse a report. `None` for fewer than [`REPORT_BYTES`] bytes, and for a **phantom** report
    /// (any slot holding [`ERROR_ROLL_OVER`] or the two other error usages, 2 and 3), which a
    /// driver must ignore rather than read as every key released. A buffer longer than eight bytes
    /// is accepted and its tail ignored.
    ///
    /// Byte 1 is not read. HID 1.11 Appendix B.1 reserves it for the keyboard maker's use, and
    /// Appendix F.4 says the host shall disregard it, so a report differs from another only in
    /// byte 0 and bytes 2 to 7.
    ///
    /// # Errors
    ///
    /// `None` when `bytes` holds fewer than [`REPORT_BYTES`] bytes, and for a phantom report.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::boot_keyboard::{BootReport, ERROR_ROLL_OVER};
    ///
    /// # fn main() {
    /// #     assert!(example().is_some());
    /// # }
    /// # fn example() -> Option<()> {
    /// let report = BootReport::parse(&[0x02, 0, 0x0b, 0, 0, 0, 0, 0])?; // left shift, usage 0x0b (h)
    /// assert_eq!((report.modifiers(), report.keys()), (0x02, [0x0b, 0, 0, 0, 0, 0]));
    /// assert_eq!(BootReport::parse(&[0, 0, ERROR_ROLL_OVER, 0, 0, 0, 0, 0]), None);
    /// # Some(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Option<BootReport> {
        if bytes.len() < REPORT_BYTES {
            return None;
        }
        let mut keys = [0u8; 6];
        keys.copy_from_slice(&bytes[2..8]);
        BootReport::new(bytes[0], keys)
    }

    /// Build a report from its modifier bitmap and its six key slots, as a test of a caller's
    /// driver feeds [`changes`]. `None` for what [`BootReport::parse`] refuses: a slot holding
    /// [`ERROR_ROLL_OVER`] or the two other error usages, 2 and 3.
    ///
    /// # Errors
    ///
    /// `None` when a slot of `keys` holds 1, 2 or 3, the error usages.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::boot_keyboard::BootReport;
    ///
    /// # fn main() {
    /// #     assert!(example().is_some());
    /// # }
    /// # fn example() -> Option<()> {
    /// let report = BootReport::new(0, [0x04, 0, 0, 0, 0, 0])?; // usage 0x04 (a)
    /// assert_eq!(BootReport::parse(&[0, 0, 0x04, 0, 0, 0, 0, 0]), Some(report));
    /// # Some(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn new(modifiers: u8, keys: [u8; 6]) -> Option<BootReport> {
        if keys.iter().any(|&k| (1..=3).contains(&k)) {
            return None;
        }
        Some(BootReport { modifiers, keys })
    }

    /// Byte 0: one bit per modifier key, in the order of usages 0xe0 to 0xe7.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::boot_keyboard::BootReport;
    ///
    /// assert_eq!(BootReport::new(0x22, [0; 6]).map(|r| r.modifiers()), Some(0x22)); // both shifts
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn modifiers(&self) -> u8 {
        self.modifiers
    }

    /// Bytes 2 to 7: the usage ids of the keys held, zero for an empty slot, in the order the
    /// device sent them, which promises nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::boot_keyboard::BootReport;
    ///
    /// assert_eq!(BootReport::RELEASED.keys(), [0; 6]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn keys(&self) -> [u8; 6] {
        self.keys
    }

    fn holds(&self, usage: u8) -> bool {
        usage != 0 && self.keys.contains(&usage)
    }

    /// The modifier keys held, one bit each in the order of byte 0: a bit set in byte 0, or a
    /// modifier usage (0xe0 to 0xe7) in a key slot. Some devices report a modifier as a bit and
    /// as a usage at once, and it is still one key held.
    pub(crate) fn held_modifiers(&self) -> u8 {
        let mut held = self.modifiers;
        for &usage in &self.keys {
            if let Some(bit) = modifier_bit(usage) {
                held |= 1 << bit;
            }
        }
        held
    }
}

/// The bit of byte 0 that a modifier usage (0xe0 to 0xe7) stands for, and `None` for any other
/// usage.
fn modifier_bit(usage: u8) -> Option<u8> {
    usage
        .checked_sub(FIRST_MODIFIER_USAGE)
        .filter(|&bit| bit < 8)
}

/// **Whether a key went down or came up.** A later release may name another action, so a `match`
/// on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyAction {
    /// The key is held in the later report and was not in the earlier one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Press,
    /// The key was held in the earlier report and is not in the later one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Release,
}

/// **One key that changed between two reports**: its usage on the Keyboard/Keypad page, and
/// whether it went down or came up. Only [`changes`] builds one, and
/// its fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyChange {
    /// The key's usage id; a modifier is 0xe0 for left control through 0xe7 for the right
    /// graphical user interface (GUI) key.
    usage: u8,
    /// Whether it went down or came up.
    action: KeyAction,
}

impl KeyChange {
    /// The key's usage id; a modifier is 0xe0 for left control through 0xe7 for right GUI.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn usage(&self) -> u8 {
        self.usage
    }

    /// Whether it went down or came up.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn action(&self) -> KeyAction {
        self.action
    }
}

/// How many positions two reports are compared at: eight modifier bits, six release slots and
/// six press slots. Each position yields at most one change, so this bounds the changes too.
const CHANGE_POSITIONS: u8 = 20;

/// **The changes between two reports, one at a time**, as [`changes`] returns them. It holds the
/// two reports and one bit for each position that changed, so it borrows nothing, allocates
/// nothing, and knows its length from the start.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct Changes {
    before: BootReport,
    after: BootReport,
    /// The modifiers the later report holds, from [`BootReport::held_modifiers`].
    held_after: u8,
    /// One bit for each position still to yield: bits 0 to 7 are the modifier bits, 8 to 13 the
    /// earlier report's slots (releases) and 14 to 19 the later report's (presses).
    pending: u32,
}

impl Changes {
    /// Whether the key in the slot at `position`, 8 to 19, changed. The modifier positions, 0 to
    /// 7, come from [`BootReport::held_modifiers`] in [`changes`].
    fn has_changed_at(before: &BootReport, after: &BootReport, position: u8) -> bool {
        // A key goes up when the earlier report holds it and the later one does not, and down
        // the other way round. Only its first slot counts, so a usage a confused device reports
        // twice changes once. A modifier usage in a slot is left to the modifier positions, so a
        // modifier reported both in byte 0 and in a slot changes once too.
        let (from, to, slot) = if position < 14 {
            (before, after, usize::from(position - 8))
        } else {
            (after, before, usize::from(position - 14))
        };
        let usage = from.keys[slot];
        usage != 0
            && modifier_bit(usage).is_none()
            && !to.holds(usage)
            && !from.keys[..slot].contains(&usage)
    }

    /// The change at `position`, which [`Changes::has_changed_at`] found changed.
    fn at(&self, position: u8) -> KeyChange {
        if position < 8 {
            let action = if self.held_after & (1 << position) != 0 {
                KeyAction::Press
            } else {
                KeyAction::Release
            };
            return KeyChange {
                usage: FIRST_MODIFIER_USAGE + position,
                action,
            };
        }
        if position < 14 {
            KeyChange {
                usage: self.before.keys[usize::from(position - 8)],
                action: KeyAction::Release,
            }
        } else {
            KeyChange {
                usage: self.after.keys[usize::from(position - 14)],
                action: KeyAction::Press,
            }
        }
    }
}

impl Iterator for Changes {
    type Item = KeyChange;

    fn next(&mut self) -> Option<KeyChange> {
        if self.pending == 0 {
            return None;
        }
        // The lowest pending bit is below twenty, so it fits a u8.
        let position = self.pending.trailing_zeros() as u8;
        self.pending &= self.pending - 1;
        Some(self.at(position))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.pending.count_ones() as usize;
        (left, Some(left))
    }
}

impl ExactSizeIterator for Changes {}

impl core::iter::FusedIterator for Changes {}

/// **What changed from `before` to `after`**, as an iterator of [`KeyChange`]s in the order that
/// types correctly: every modifier change first, in bit order, then the keys released, then the
/// keys pressed. A modifier is its usage, 0xe0 for left control through 0xe7 for right GUI, so
/// every change names a usage of the Keyboard/Keypad page. Shift and a letter arriving in one
/// report must reach the keymap shift first, which is why modifiers lead; a key released and
/// another pressed in one report is a roll, and the release first is what a person did. Every
/// usage the device reports is delivered; the caller skips what it does not handle.
///
/// A key is one change however a device reports it. A usage in two key slots of one report counts
/// once. A modifier counts as held when its bit in byte 0 is set or its usage (0xe0 to 0xe7) is in
/// a key slot, and it changes, at its modifier position, only when that answer changes: a device
/// that reports left shift in byte 0 and as 0xe1 in a slot gives one press, not two.
///
/// At most twenty changes: eight modifiers, six releases, six presses. A caller that wants a
/// callback writes `changes(&before, &after).for_each(...)`.
///
/// # Examples
///
/// Shift and `h` arrive together in one report, so the shift press comes first:
///
/// ```
/// use universal_serial_bus_host::boot_keyboard::{BootReport, KeyAction, changes};
///
/// # fn main() {
/// #     assert!(example().is_some());
/// # }
/// # fn example() -> Option<()> {
/// let before = BootReport::RELEASED;
/// let after = BootReport::parse(&[0x02, 0, 0x0b, 0, 0, 0, 0, 0])?; // left shift, usage 0x0b (h)
/// let seen: Vec<(u8, KeyAction)> = changes(&before, &after)
///     .map(|change| (change.usage(), change.action()))
///     .collect();
/// assert_eq!(seen, [(0xe1, KeyAction::Press), (0x0b, KeyAction::Press)]); // LeftShift, then h
/// # Some(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn changes(before: &BootReport, after: &BootReport) -> Changes {
    let held_after = after.held_modifiers();
    let mut pending = u32::from(before.held_modifiers() ^ held_after);
    for position in 8..CHANGE_POSITIONS {
        if Changes::has_changed_at(before, after, position) {
            pending |= 1 << position;
        }
    }
    Changes {
        before: *before,
        after: *after,
        held_after,
        pending,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    use super::*;
    use crate::descriptor::{CONFIGURATION_HEADER_BYTES, Descriptors};

    /// QEMU's `usb-kbd` configuration, as the device sends it.
    const QEMU_USB_KEYBOARD: [u8; 34] = [
        9, 2, 34, 0, 1, 1, 6, 0xa0, 50, // configuration
        9, 4, 0, 0, 1, 3, 1, 1, 0, // interface 0, HID boot keyboard
        9, 0x21, 0x11, 1, 0, 1, 0x22, 63, 0, // HID descriptor
        7, 5, 0x81, 3, 8, 0, 7, // endpoint 1 IN, interrupt, 8 bytes, bInterval 7
    ];

    #[test]
    fn the_class_requests_are_sent_to_the_interface() {
        assert_eq!(
            set_boot_protocol(2).to_u64().to_le_bytes(),
            [0x21, 0x0b, 0, 0, 2, 0, 0, 0]
        );
        assert_eq!(
            set_idle_forever(0).to_u64().to_le_bytes(),
            [0x21, 0x0a, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn the_lights_request_carries_one_byte_of_output_report() {
        assert_eq!(set_lights(3).to_le_bytes(), [0x21, 0x09, 0, 2, 3, 0, 1, 0]);
        assert!(!set_lights(3).is_device_to_host());
    }

    /// Each light is its own bit, in the order HID 1.11 Appendix B.1's descriptor lists light usages
    /// 1 to 5. Every field is named with its bit, so two fields swapped fail.
    #[test]
    fn each_light_is_its_own_bit() {
        let off = Lights::default();
        let cases = [
            (
                Lights {
                    num_lock: true,
                    ..off
                },
                0x01,
            ),
            (
                Lights {
                    caps_lock: true,
                    ..off
                },
                0x02,
            ),
            (
                Lights {
                    scroll_lock: true,
                    ..off
                },
                0x04,
            ),
            (
                Lights {
                    compose: true,
                    ..off
                },
                0x08,
            ),
            (Lights { kana: true, ..off }, 0x10),
            (off, 0x00),
        ];
        for (lights, byte) in cases {
            assert_eq!(lights.to_le_bytes(), [byte], "{lights:?}");
        }
    }

    #[test]
    fn the_refusals_name_their_fact() {
        use std::string::ToString;
        assert_eq!(
            BootKeyboardError::from(DescriptorError::Truncated).to_string(),
            DescriptorError::Truncated.to_string()
        );
        assert_eq!(
            BootKeyboardError::NoBootKeyboard.to_string(),
            "no boot keyboard interface in the configuration"
        );
        assert_eq!(
            BootKeyboardError::NoInterruptIn { interface: 2 }.to_string(),
            "boot keyboard interface 2 has no interrupt in endpoint"
        );
        assert_eq!(
            BootKeyboardError::PacketTooSmall {
                maximum_packet_size_bytes: 4
            }
            .to_string(),
            "interrupt endpoint packets of 4 bytes cannot hold an eight-byte boot report"
        );
    }

    #[test]
    fn qemus_keyboard_is_found() {
        assert_eq!(
            find_boot_keyboard(&QEMU_USB_KEYBOARD),
            Ok(BootKeyboard {
                configuration: 1,
                interface: 0,
                endpoint: 0x81,
                maximum_packet_size_bytes: 8,
                interval: 7,
            })
        );
    }

    /// **A composite keyboard**, the common real shape: interface 0 is the boot keyboard, interface
    /// 1 is a media-key HID interface with no boot subclass, each with its own endpoint. The walk
    /// must take interface 0's endpoint and not the last one it saw.
    #[test]
    fn a_composite_keyboard_answers_its_boot_interface() {
        let configuration = [
            9, 2, 59, 0, 2, 1, 0, 0xa0, 50, // configuration, two interfaces
            9, 4, 0, 0, 1, 3, 1, 1, 0, // interface 0: boot keyboard
            9, 0x21, 0x11, 1, 0, 1, 0x22, 65, 0, //
            7, 5, 0x81, 3, 8, 0, 10, // endpoint 1 IN
            9, 4, 1, 0, 1, 3, 0, 0, 0, // interface 1: HID, no boot subclass
            9, 0x21, 0x11, 1, 0, 1, 0x22, 50, 0, //
            7, 5, 0x82, 3, 16, 0, 10, // endpoint 2 IN
        ];
        let k = find_boot_keyboard(&configuration).unwrap();
        assert_eq!((k.interface, k.endpoint), (0, 0x81));
    }

    /// The boot interface second, behind a mouse: the walk keeps looking.
    #[test]
    fn a_keyboard_behind_another_interface_is_found() {
        let configuration = [
            9, 2, 41, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 1, 3, 1, 2, 0, // interface 0: boot MOUSE (protocol 2)
            7, 5, 0x81, 3, 4, 0, 10, //
            9, 4, 1, 0, 1, 3, 1, 1, 0, // interface 1: boot keyboard
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        let k = find_boot_keyboard(&configuration).unwrap();
        assert_eq!((k.interface, k.endpoint), (1, 0x82));
    }

    /// A mass-storage stick is not a keyboard, and says so rather than failing somewhere later.
    #[test]
    fn a_storage_device_is_refused_as_not_a_keyboard() {
        let configuration = [
            9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
            9, 4, 0, 0, 2, 8, 6, 0x50, 0, // mass storage, SCSI, bulk-only
            7, 5, 0x81, 2, 0, 2, 0, // bulk IN
            7, 5, 0x02, 2, 0, 2, 0, // bulk OUT
        ];
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::NoBootKeyboard)
        );
    }

    /// An endpoint in the direction `OUT`, host to device, or a bulk one, under a keyboard
    /// interface is not where reports arrive.
    #[test]
    fn only_an_interrupt_in_endpoint_counts() {
        let configuration = [
            9, 2, 32, 0, 1, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 2, 3, 1, 1, 0, //
            7, 5, 0x01, 3, 8, 0, 10, // interrupt OUT (the LED endpoint some keyboards have)
            7, 5, 0x82, 2, 8, 0, 10, // bulk IN
        ];
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::NoInterruptIn { interface: 0 })
        );
    }

    /// Endpoint number 0 is the control endpoint, which no endpoint descriptor may name: an
    /// interrupt `IN` descriptor claiming it is not where reports arrive.
    #[test]
    fn an_endpoint_numbered_zero_is_not_the_report_endpoint() {
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[29] = 0x80; // bEndpointAddress: IN, number 0
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::NoInterruptIn { interface: 0 })
        );
    }

    /// **A zero length is the infinite loop**, and a length past the end is the overrun. Both stop
    /// the walk and name the offset.
    #[test]
    fn a_zero_or_overlong_length_is_malformed_and_never_loops() {
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[9] = 0; // the interface descriptor's bLength
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::Descriptor(DescriptorError::Malformed {
                offset_bytes: 9
            }))
        );
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[27] = 200; // the endpoint descriptor claims to run far past the end
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::Descriptor(DescriptorError::Malformed {
                offset_bytes: 27
            }))
        );
    }

    /// A defect after the keyboard was found does not lose the keyboard.
    #[test]
    fn a_trailing_defect_after_the_keyboard_is_tolerated() {
        let mut configuration = [0u8; 36];
        configuration[..34].copy_from_slice(&QEMU_USB_KEYBOARD);
        configuration[2] = 36; // wTotalLength covers the junk
        configuration[34] = 0; // a zero-length descriptor
        assert!(find_boot_keyboard(&configuration).is_ok());
    }

    /// A buffer that holds less than `wTotalLength` is refused before the walk, at every length
    /// from the header to one byte short, and not read as a shorter configuration.
    #[test]
    fn a_read_cut_short_is_refused_as_incomplete() {
        for len in CONFIGURATION_HEADER_BYTES..QEMU_USB_KEYBOARD.len() {
            assert_eq!(
                find_boot_keyboard(&QEMU_USB_KEYBOARD[..len]),
                Err(BootKeyboardError::Descriptor(DescriptorError::Incomplete {
                    received_length_bytes: len as u16,
                    total_length_bytes: 34,
                }))
            );
        }
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[2] = 0xff;
        configuration[3] = 0xff;
        assert_eq!(
            Descriptors::new(&configuration).err(),
            Some(DescriptorError::Incomplete {
                received_length_bytes: 34,
                total_length_bytes: 0xffff,
            })
        );
        assert_eq!(
            find_boot_keyboard(&configuration[..4]),
            Err(BootKeyboardError::Descriptor(DescriptorError::Truncated))
        );
    }

    /// A boot mouse whose endpoint is big enough for a keyboard report is still a mouse: every
    /// one of class, subclass and protocol has to match.
    #[test]
    fn a_boot_mouse_with_a_wide_endpoint_is_passed_over() {
        let configuration = [
            9, 2, 41, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 1, 3, 1, 2, 0, // interface 0: boot mouse
            7, 5, 0x81, 3, 8, 0, 10, // 8 bytes, as wide as a keyboard report
            9, 4, 1, 0, 1, 3, 1, 1, 0, // interface 1: boot keyboard
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        let k = find_boot_keyboard(&configuration).unwrap();
        assert_eq!((k.interface, k.endpoint), (1, 0x82));
    }

    /// A descriptor of type interface or endpoint too short for its layout is refused with its
    /// offset: skipping it would leave the previous interface open and hand the next interface's
    /// endpoint to it. A two-byte vendor descriptor is well formed and skipped.
    #[test]
    fn a_short_interface_or_endpoint_is_malformed_and_two_bytes_is_enough() {
        let configuration = [
            9, 2, 27, 0, 1, 1, 0, 0xa0, 50, //
            2, 0xff, // a vendor descriptor of length and type alone
            9, 4, 0, 0, 1, 3, 1, 1, 0, // the boot keyboard
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        let k = find_boot_keyboard(&configuration).unwrap();
        assert_eq!((k.interface, k.endpoint), (0, 0x82));

        let short_interface = [
            9, 2, 29, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 0, 3, 1, 1, 0, // boot keyboard with no endpoint
            4, 4, 1, 0, // an interface cut short
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        assert_eq!(
            find_boot_keyboard(&short_interface),
            Err(BootKeyboardError::Descriptor(DescriptorError::Malformed {
                offset_bytes: 18
            }))
        );
        let short_endpoint = [
            9, 2, 22, 0, 1, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 1, 3, 1, 1, 0, //
            4, 5, 0x81, 3, // an endpoint cut short
        ];
        assert_eq!(
            find_boot_keyboard(&short_endpoint),
            Err(BootKeyboardError::Descriptor(DescriptorError::Malformed {
                offset_bytes: 18
            }))
        );
    }

    /// A boot interface with no endpoint, then a non-boot HID interface with one: the walk
    /// refuses with the boot interface's number, and does not take the other's endpoint.
    #[test]
    fn a_boot_interface_without_an_endpoint_is_refused_by_number() {
        let configuration = [
            9, 2, 34, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 0, 3, 1, 1, 0, // interface 0: boot keyboard, zero endpoints
            9, 4, 1, 0, 1, 3, 0, 0, 0, // interface 1: HID, not boot
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::NoInterruptIn { interface: 0 })
        );
    }

    /// The reserved bits of `bEndpointAddress` do not reach the caller.
    #[test]
    fn the_endpoint_carries_only_its_number_and_direction() {
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[29] = 0xf1;
        assert_eq!(find_boot_keyboard(&configuration).unwrap().endpoint, 0x81);
    }

    /// A boot keyboard interface whose only interrupt `IN` endpoint is too narrow, or which has
    /// none, is passed over for a later boot keyboard interface that has a wide one.
    #[test]
    fn a_boot_interface_without_a_usable_endpoint_falls_through_to_the_next() {
        let narrow_first = [
            9, 2, 41, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 1, 3, 1, 1, 0, // interface 0: boot keyboard
            7, 5, 0x81, 3, 4, 0, 10, // four bytes, too narrow for a report
            9, 4, 1, 0, 1, 3, 1, 1, 0, // interface 1: boot keyboard
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        let k = find_boot_keyboard(&narrow_first).unwrap();
        assert_eq!((k.interface, k.endpoint), (1, 0x82));

        let none_first = [
            9, 2, 34, 0, 2, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 0, 3, 1, 1, 0, // interface 0: boot keyboard, no endpoint
            9, 4, 1, 0, 1, 3, 1, 1, 0, // interface 1: boot keyboard
            7, 5, 0x82, 3, 8, 0, 10, //
        ];
        let k = find_boot_keyboard(&none_first).unwrap();
        assert_eq!((k.interface, k.endpoint), (1, 0x82));
    }

    /// Within one interface, a narrow interrupt `IN` endpoint before a wide one yields to the wide
    /// one: the answer is the first endpoint that can carry a report, not the first endpoint.
    #[test]
    fn a_narrow_endpoint_yields_to_a_wide_one_in_the_same_interface() {
        let configuration = [
            9, 2, 32, 0, 1, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 2, 3, 1, 1, 0, //
            7, 5, 0x81, 3, 4, 0, 10, // four bytes
            7, 5, 0x82, 3, 8, 0, 10, // eight bytes
        ];
        let k = find_boot_keyboard(&configuration).unwrap();
        assert_eq!(
            (k.interface, k.endpoint, k.maximum_packet_size_bytes),
            (0, 0x82, 8)
        );
    }

    /// A boot keyboard offered only at alternate setting 1 is not found: `SET_CONFIGURATION`
    /// selects alternate setting 0, and there the interface is something else.
    #[test]
    fn a_keyboard_only_at_another_alternate_setting_is_not_found() {
        let configuration = [
            9, 2, 41, 0, 1, 1, 0, 0xa0, 50, //
            9, 4, 0, 0, 1, 3, 0, 0, 0, // interface 0, alternate setting 0: HID, not boot
            7, 5, 0x81, 3, 8, 0, 10, //
            9, 4, 0, 1, 1, 3, 1, 1, 0, // interface 0, alternate setting 1: boot keyboard
            7, 5, 0x81, 3, 8, 0, 10, //
        ];
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::NoBootKeyboard)
        );
    }

    /// A keyboard whose endpoint cannot carry one report in a packet is refused by name.
    #[test]
    fn an_endpoint_smaller_than_a_report_is_refused() {
        let mut configuration = QEMU_USB_KEYBOARD;
        configuration[31] = 4; // wMaxPacketSize
        assert_eq!(
            find_boot_keyboard(&configuration),
            Err(BootKeyboardError::PacketTooSmall {
                maximum_packet_size_bytes: 4
            })
        );
    }
    fn report(modifiers: u8, keys: &[u8]) -> BootReport {
        let mut b = [0u8; 8];
        b[0] = modifiers;
        b[2..2 + keys.len()].copy_from_slice(keys);
        BootReport::parse(&b).unwrap()
    }

    /// One more than the twenty changes a pair of reports can hold. The test helpers read no
    /// further, so an iterator that never ends fails a test instead of filling memory.
    const MOST_CHANGES: usize = 21;

    /// The changes as the usages the device sent, pressed or not.
    fn usages(a: &BootReport, b: &BootReport) -> Vec<(u8, bool)> {
        changes(a, b)
            .take(MOST_CHANGES)
            .map(|change| (change.usage, change.action == KeyAction::Press))
            .collect()
    }

    /// **`changes` speaks usages**: a modifier is 0xe0 to 0xe7 in bit order, and every usage
    /// the device reports is delivered to the caller.
    #[test]
    fn changes_emits_hid_usages_and_modifiers_as_their_own_usages() {
        assert_eq!(
            usages(&BootReport::RELEASED, &report(0x82, &[0x0b])),
            [(0xe1, true), (0xe7, true), (0x0b, true)]
        );
        assert_eq!(
            usages(&report(0x01, &[0x74]), &BootReport::RELEASED),
            [(0xe0, false), (0x74, false)] // 0x74 Execute
        );
    }

    /// **`echo hello`, typed the way QEMU's `sendkey` presses it**: one key down, then up, eleven
    /// times. What the end-to-end gate types, decoded on the host.
    #[test]
    fn echo_hello_decodes_key_by_key() {
        let mut state = BootReport::RELEASED;
        let mut presses: Vec<u8> = Vec::new();
        for usage in [
            0x08u8, 0x06, 0x0b, 0x12, 0x2c, 0x0b, 0x08, 0x0f, 0x0f, 0x12, 0x28,
        ] {
            for next in [report(0, &[usage]), BootReport::RELEASED] {
                presses.extend(
                    changes(&state, &next)
                        .take(MOST_CHANGES)
                        .filter(|change| change.action == KeyAction::Press)
                        .map(|change| change.usage),
                );
                state = next;
            }
        }
        // e c h o space h e l l o enter, as the usages the device sent.
        assert_eq!(
            presses,
            [
                0x08, 0x06, 0x0b, 0x12, 0x2c, 0x0b, 0x08, 0x0f, 0x0f, 0x12, 0x28
            ]
        );
    }

    #[test]
    fn shift_and_a_letter_together_deliver_shift_first() {
        assert_eq!(
            usages(&BootReport::RELEASED, &report(0x20, &[0x04])), // right shift + a
            [(0xe5, true), (0x04, true)]
        );
    }

    /// A modifier held across two reports changes nothing, and letting it go is a release.
    #[test]
    fn a_held_modifier_is_quiet_and_its_release_is_a_release() {
        let shift_a = report(0x20, &[0x04]);
        let shift_a_b = report(0x20, &[0x04, 0x05]);
        assert_eq!(usages(&shift_a, &shift_a_b), [(0x05, true)]);
        assert_eq!(
            usages(&shift_a_b, &report(0, &[0x04, 0x05])),
            [(0xe5, false)]
        );
    }

    /// A roll: `a` still held, `b` pressed, then `a` released while `b` stays.
    #[test]
    fn a_roll_presses_each_key_once_and_releases_it_once() {
        let a = report(0, &[0x04]);
        let a_b = report(0, &[0x04, 0x05]);
        let b = report(0, &[0x05]);
        assert_eq!(usages(&a, &a_b), [(0x05, true)]);
        // Slot order is not promised, so `b` moving to slot 0 must not read as a new press.
        assert_eq!(usages(&a_b, &b), [(0x04, false)]);
    }

    #[test]
    fn a_phantom_report_is_refused_rather_than_read_as_a_release() {
        assert_eq!(BootReport::parse(&[0, 0, 1, 1, 1, 1, 1, 1]), None);
        assert_eq!(BootReport::parse(&[0, 0, 0, 0]), None);
    }

    /// The iterator knows how many changes are left, and an exhausted one stays exhausted.
    #[test]
    fn the_changes_iterator_knows_its_length_and_stays_done() {
        let mut all = changes(&report(0xff, &[4, 5, 6, 7, 8, 9]), &BootReport::RELEASED);
        assert_eq!(all.len(), 14);
        assert_eq!(all.by_ref().take(MOST_CHANGES).count(), 14);
        assert_eq!(all.len(), 0);
        assert_eq!(all.next(), None);
        let mut most = changes(
            &report(0x0f, &[4, 5, 6, 7, 8, 9]),
            &report(0xf0, &[10, 11, 12, 13, 14, 15]),
        );
        assert_eq!(most.len(), 20);
        assert_eq!(most.next().map(|change| change.usage), Some(0xe0));
        assert_eq!(most.size_hint(), (19, Some(19)));
        assert_eq!(most.take(MOST_CHANGES).count(), 19);
    }

    /// The constructor refuses what the parser refuses, and reads back what it was given.
    #[test]
    fn a_built_report_is_one_the_parser_would_accept() {
        for error in 1..=3 {
            assert_eq!(BootReport::new(0, [0, 0, error, 0, 0, 0]), None);
        }
        let built = BootReport::new(0x22, [0x04, 0, 0, 0, 0, 0x05]).unwrap();
        assert_eq!(built.modifiers(), 0x22);
        assert_eq!(built.keys(), [0x04, 0, 0, 0, 0, 0x05]);
        assert_eq!(
            Some(built),
            BootReport::parse(&[0x22, 0xff, 0x04, 0, 0, 0, 0, 0x05])
        );
    }

    /// A device that reports one usage in two slots presses it once.
    #[test]
    fn a_duplicated_usage_presses_once() {
        assert_eq!(
            usages(&BootReport::RELEASED, &report(0, &[0x04, 0x04])),
            [(0x04, true)]
        );
    }

    /// A modifier reported both in byte 0 and as its usage in a key slot is one key: one press,
    /// in the modifier position, and one release. Moving it from one form to the other changes
    /// nothing, and a modifier reported only in a slot is still a modifier. The usage after the
    /// last modifier, 0xe8, is an ordinary key.
    #[test]
    fn a_modifier_in_a_key_slot_is_the_same_modifier() {
        let both = report(0x02, &[0xe1, 0x04]); // left shift as a bit and as a usage, then a
        assert_eq!(
            usages(&BootReport::RELEASED, &both),
            [(0xe1, true), (0x04, true)]
        );
        assert_eq!(
            usages(&both, &BootReport::RELEASED),
            [(0xe1, false), (0x04, false)]
        );
        assert_eq!(usages(&report(0x02, &[]), &report(0, &[0xe1])), []);
        assert_eq!(
            usages(&BootReport::RELEASED, &report(0, &[0xe7])),
            [(0xe7, true)]
        );
        assert_eq!(
            usages(&BootReport::RELEASED, &report(0, &[0xe8])),
            [(0xe8, true)]
        );
    }

    /// A device that reports one usage in two slots of the earlier report releases it once.
    #[test]
    fn a_duplicated_usage_releases_once() {
        assert_eq!(
            usages(&report(0, &[0x04, 0x04]), &BootReport::RELEASED),
            [(0x04, false)]
        );
    }
}

#[cfg(test)]
mod accessor_tests {
    use super::*;

    /// **Each accessor of `BootKeyboard` answers its field**, each held at a value of its own.
    #[test]
    fn the_boot_keyboard_accessors_answer_their_fields() {
        let value = BootKeyboard {
            configuration: 10,
            interface: 17,
            endpoint: 24,
            maximum_packet_size_bytes: 321,
            interval: 38,
        };
        assert_eq!(value.configuration_value(), 10);
        assert_eq!(value.interface(), 17);
        assert_eq!(value.endpoint(), 24);
        assert_eq!(value.maximum_packet_size_bytes(), 321);
        assert_eq!(value.interval(), 38);
    }

    /// **Each accessor of `KeyChange` answers its field**, each held at a value of its own.
    #[test]
    fn the_key_change_accessors_answer_their_fields() {
        let value = KeyChange {
            usage: 10,
            action: KeyAction::Release,
        };
        assert_eq!(value.usage(), 10);
        assert_eq!(value.action(), KeyAction::Release);
    }
}
