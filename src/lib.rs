#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]
//! Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).

/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "uac")]
#[doc(alias = "usb audio")]
pub mod audio;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod boot_keyboard;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod boot_mouse;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
#[doc(alias = "cdc")]
#[doc(alias = "acm")]
pub mod communications_device;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod descriptor;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod device_state;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod enumeration;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
#[doc(alias = "cdc")]
#[doc(alias = "ecm")]
#[doc(alias = "ncm")]
pub mod ethernet_device;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod hub;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "hid")]
pub mod human_interface_device;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod mass_storage;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod request;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "usb")]
pub mod vendor_serial;

pub use descriptor::{BinaryObjectStoreError, DescriptorError};

#[cfg(kani)]
mod verification;
