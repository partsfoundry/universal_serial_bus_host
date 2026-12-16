#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]
//! Name: unrecorded.

#[doc(alias = "uac")]
#[doc(alias = "usb audio")]
pub mod audio;
#[doc(alias = "usb")]
pub mod boot_keyboard;
#[doc(alias = "usb")]
pub mod boot_mouse;
#[doc(alias = "usb")]
#[doc(alias = "cdc")]
#[doc(alias = "acm")]
pub mod communications_device;
#[doc(alias = "usb")]
pub mod descriptor;
#[doc(alias = "usb")]
pub mod device_state;
#[doc(alias = "usb")]
pub mod enumeration;
#[doc(alias = "usb")]
#[doc(alias = "cdc")]
#[doc(alias = "ecm")]
#[doc(alias = "ncm")]
pub mod ethernet_device;
#[doc(alias = "usb")]
pub mod hub;
#[doc(alias = "hid")]
pub mod human_interface_device;
#[doc(alias = "usb")]
pub mod mass_storage;
#[doc(alias = "usb")]
pub mod request;
#[doc(alias = "usb")]
pub mod vendor_serial;

pub use descriptor::{BinaryObjectStoreError, DescriptorError};

#[cfg(kani)]
mod verification;
