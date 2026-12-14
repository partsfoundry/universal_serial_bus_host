//! The two memory windows a driver needs: the controller's registers and the direct memory access
//! (DMA) pages it reads and writes.
//!
//! The controller reaches the DMA pages by physical address, so this module reads each page's physical
//! address from `/proc/self/pagemap`. That read needs root, and a page must be present before the
//! read answers; [`DirectMemoryAccess::new`] touches and locks every page first. Locking keeps a
//! page from swap, not from migration, which docs/reference-integration.md names under its limits.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::AsRawFd;

/// The page size every structure in the driver's DMA region uses.
pub const PAGE_BYTES: u64 = 4096;

const PROTECTION_READ: i32 = 1;
const PROTECTION_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;
const MAP_PRIVATE: i32 = 2;
const MAP_ANONYMOUS: i32 = 0x20;
const MAP_POPULATE: i32 = 0x8000;
const LINUX_REBOOT_CMD_POWER_OFF: i32 = 0x4321_fedc;

unsafe extern "C" {
    fn mmap(
        address: *mut u8,
        length: usize,
        protection: i32,
        flags: i32,
        file_descriptor: i32,
        offset: i64,
    ) -> *mut u8;
    fn mlock(address: *const u8, length: usize) -> i32;
    fn sync();
    fn reboot(command: i32) -> i32;
}

/// **The driver's DMA region**: one mapping whose pages are not necessarily next to each other in
/// physical memory. The controller is given each page's own physical address.
pub struct DirectMemoryAccess {
    base: *mut u32,
    bytes: u64,
    physical: Vec<u64>,
}

impl DirectMemoryAccess {
    /// Map `pages` host pages, lock them, and read each page's physical address.
    #[expect(
        clippy::cast_ptr_alignment,
        reason = "mmap returns a page-aligned address, so a pointer to a 4-byte word is aligned"
    )]
    pub fn new(pages: u64) -> Result<DirectMemoryAccess, String> {
        let bytes = pages * PAGE_BYTES;
        // SAFETY: an anonymous private mapping aliases no file and no other mapping.
        let base = unsafe {
            mmap(
                core::ptr::null_mut(),
                bytes as usize,
                PROTECTION_READ | PROTECTION_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE,
                -1,
                0,
            )
        };
        if base as isize == -1 {
            return Err(format!("mmap of {bytes} bytes for the DMA region failed"));
        }
        // SAFETY: `base` is the mapping just made, `bytes` long.
        let locked = unsafe { mlock(base, bytes as usize) };
        if locked != 0 {
            return Err("mlock of the DMA region failed".into());
        }
        // SAFETY: every byte is inside the mapping, and zeroing it makes each page present for the
        // page-map read below.
        unsafe { core::ptr::write_bytes(base, 0, bytes as usize) };
        let mut physical = Vec::with_capacity(pages as usize);
        for page in 0..pages {
            // SAFETY: the page is inside the mapping and touched above.
            physical.push(physical_address(base as u64 + page * PAGE_BYTES)?);
        }
        Ok(DirectMemoryAccess {
            base: base.cast::<u32>(),
            bytes,
            physical,
        })
    }

    /// The physical address of `offset` bytes from the region's base.
    pub fn physical(&self, offset: u64) -> u64 {
        self.physical[(offset / PAGE_BYTES) as usize] + offset % PAGE_BYTES
    }

    pub fn read_u32(&self, offset: u64) -> u32 {
        assert!(
            offset + 4 <= self.bytes && offset % 4 == 0,
            "read_u32 offset {offset:#x} of {:#x}",
            self.bytes
        );
        // SAFETY: inside the mapping and aligned (asserted above); the controller writes this
        // memory behind the compiler's back, so the read is volatile.
        unsafe { self.base.add((offset / 4) as usize).read_volatile() }
    }

    pub fn write_u32(&self, offset: u64, value: u32) {
        assert!(
            offset + 4 <= self.bytes && offset % 4 == 0,
            "write_u32 offset {offset:#x} of {:#x}",
            self.bytes
        );
        // SAFETY: inside the mapping and aligned (asserted above); the controller reads this
        // memory, so the write is volatile.
        unsafe { self.base.add((offset / 4) as usize).write_volatile(value) };
    }

    pub fn write_u64(&self, offset: u64, value: u64) {
        self.write_u32(offset, value as u32);
        self.write_u32(offset + 4, (value >> 32) as u32);
    }

    pub fn slice(&self, offset: u64, length: usize) -> &[u8] {
        assert!(offset + length as u64 <= self.bytes);
        // SAFETY: inside the mapping (asserted above); the controller finished writing the bytes
        // before the transfer that waited for them.
        unsafe { core::slice::from_raw_parts(self.base.cast::<u8>().add(offset as usize), length) }
    }

    pub fn zero_page(&self, page: u64) {
        for offset in (0..PAGE_BYTES).step_by(8) {
            self.write_u64(page * PAGE_BYTES + offset, 0);
        }
    }
}

/// The physical address behind one virtual address of this process: the page frame number is bits 0 to
/// 54 of the page's 8-byte entry, valid when bit 63 (present) is set.
fn physical_address(virtual_address: u64) -> Result<u64, String> {
    let mut page_map =
        File::open("/proc/self/pagemap").map_err(|error| format!("pagemap: {error}"))?;
    let mut entry = [0u8; 8];
    page_map
        .seek(SeekFrom::Start(virtual_address / PAGE_BYTES * 8))
        .and_then(|_| page_map.read_exact(&mut entry))
        .map_err(|error| format!("pagemap read: {error}"))?;
    let entry = u64::from_le_bytes(entry);
    let page_frame_number = entry & ((1 << 55) - 1);
    if entry >> 63 == 0 || page_frame_number == 0 {
        return Err("pagemap gives no frame (not root, or the page is not present)".into());
    }
    Ok(page_frame_number * PAGE_BYTES + virtual_address % PAGE_BYTES)
}

/// Base Address Register 0, mapped from the device's `resource0` file.
pub struct Registers {
    base: *mut u32,
    bytes: u64,
}

impl Registers {
    /// Map one Base Address Register from the device's `resource<bar>` file: BAR 0 for an
    /// Extensible Host Controller Interface (xHCI) controller, BAR 4 for an Enhanced Host
    /// Controller Interface (EHCI) one.
    #[expect(
        clippy::cast_ptr_alignment,
        reason = "mmap returns a page-aligned address, so a pointer to a 4-byte word is aligned"
    )]
    pub fn map_resource(device: &std::path::Path, resource: &str) -> Result<Registers, String> {
        let path = device.join(resource);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let bytes = file
            .metadata()
            .map_err(|error| format!("{}: {error}", path.display()))?
            .len();
        // SAFETY: a shared mapping of the whole register file, which stays valid after the file
        // closes; nothing else in this process maps it.
        let base = unsafe {
            mmap(
                core::ptr::null_mut(),
                bytes as usize,
                PROTECTION_READ | PROTECTION_WRITE,
                MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if base as isize == -1 {
            return Err(format!("mmap of {} failed", path.display()));
        }
        Ok(Registers {
            base: base.cast::<u32>(),
            bytes,
        })
    }

    pub fn read(&self, offset: u64) -> u32 {
        assert!(offset + 4 <= self.bytes && offset % 4 == 0);
        // SAFETY: inside the mapping and aligned (asserted above); a register read is volatile.
        unsafe { core::ptr::read_volatile(self.base.add(offset as usize / 4)) }
    }

    pub fn write(&self, offset: u64, value: u32) {
        assert!(offset + 4 <= self.bytes && offset % 4 == 0);
        // SAFETY: inside the mapping and aligned (asserted above); a register write is volatile.
        unsafe { core::ptr::write_volatile(self.base.add(offset as usize / 4), value) };
    }

    /// A 64-bit register as two 32-bit writes, low half first, which the specification allows.
    pub fn write_u64(&self, offset: u64, value: u64) {
        self.write(offset, value as u32);
        self.write(offset + 4, (value >> 32) as u32);
    }
}

/// Power the machine off, so a guest started for one run ends that run.
pub fn power_off() {
    // SAFETY: both calls take no pointer; process 1 powering off is the end of the run it started
    // for.
    unsafe {
        sync();
        reboot(LINUX_REBOOT_CMD_POWER_OFF);
    }
}
