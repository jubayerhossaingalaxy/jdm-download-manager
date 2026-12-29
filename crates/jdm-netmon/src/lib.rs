//! JDM network monitor over WinDivert (mandatory signed driver per the
//! owner's decision — but absence must fail honestly and leave browser
//! extension + clipboard capture working, per AGENTS.md safety rules).
//!
//! Design:
//! - `WinDivert.dll` is loaded dynamically at runtime; nothing is linked
//!   at build time, so the app starts fine on a machine without the
//!   driver and reports [`Availability::DriverUnavailable`].
//! - Capture runs in SNIFF + RECV_ONLY mode: JDM observes packets, it
//!   never sits in the forwarding path, so a crash cannot break the
//!   user's network.
//! - Packet/HTTP/TLS-SNI parsing is pure code in [`packet`] and fully
//!   tested on Linux. The FFI surface is the documented WinDivert API
//!   (WinDivertOpen/Recv/Send/Close); real driver behaviour is NOT
//!   verified until the owner's Windows test / windows CI runner.
//!
//! Elevation note: WinDivertOpen requires administrator rights. The app
//! runs as a normal user, so the parent/installer must decide how the
//! monitor is hosted (elevated helper process or service). This crate
//! surfaces that as an honest error instead of pretending to work.

pub mod packet;

use std::fmt;

/// WinDivert layers (documented values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Layer {
    Network = 0,
    Flow = 1,
    Socket = 2,
    Reflect = 3,
}

/// WinDivert open flags (documented values).
pub mod flags {
    pub const SNIFF: u64 = 0x0001;
    pub const DROP: u64 = 0x0002;
    pub const RECV_ONLY: u64 = 0x0004;
    pub const SEND_ONLY: u64 = 0x0008;
    pub const NO_INSTALL: u64 = 0x0010;
    pub const FRAGMENTS: u64 = 0x0020;
    /// JDM's observation mode: copy of packets, never blocks traffic.
    pub const JDM_OBSERVE: u64 = SNIFF | RECV_ONLY;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetmonError {
    /// Not Windows: the stub always returns this.
    UnsupportedPlatform,
    /// WinDivert.dll could not be loaded (driver not installed).
    DriverUnavailable(String),
    /// WinDivertOpen failed; `os_error` is GetLastError (5 = access
    /// denied, i.e. not elevated; 2 = driver file missing).
    OpenFailed {
        os_error: u32,
    },
    RecvFailed {
        os_error: u32,
    },
    InvalidFilter(String),
}

impl fmt::Display for NetmonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform => write!(f, "network monitor is Windows-only"),
            Self::DriverUnavailable(reason) => {
                write!(f, "WinDivert driver unavailable: {reason}")
            }
            Self::OpenFailed { os_error } => {
                write!(f, "WinDivertOpen failed (Windows error {os_error})")
            }
            Self::RecvFailed { os_error } => {
                write!(f, "WinDivertRecv failed (Windows error {os_error})")
            }
            Self::InvalidFilter(reason) => write!(f, "invalid capture filter: {reason}"),
        }
    }
}
impl std::error::Error for NetmonError {}

/// Honest status for the UI / Options — Browser Integration page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    /// DLL loaded; opening still needs elevation + installed driver.
    DllPresent,
    DriverUnavailable(String),
    UnsupportedPlatform,
}

/// What to observe. Defaults: outbound TCP to 80/443 (download hints).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterSpec {
    pub outbound_only: bool,
    pub tcp_ports: Vec<u16>,
    pub include_udp: bool,
}

impl Default for FilterSpec {
    fn default() -> Self {
        Self {
            outbound_only: true,
            tcp_ports: vec![80, 443],
            include_udp: false,
        }
    }
}

impl FilterSpec {
    /// Build a WinDivert filter-language string. Only numbers and fixed
    /// keywords are interpolated, so there is no filter injection surface.
    pub fn to_filter_string(&self) -> Result<String, NetmonError> {
        if self.tcp_ports.is_empty() && !self.include_udp {
            return Err(NetmonError::InvalidFilter("no ports selected".to_string()));
        }
        if self.tcp_ports.contains(&0) {
            return Err(NetmonError::InvalidFilter("port 0 is invalid".into()));
        }
        let mut clauses: Vec<String> = Vec::new();
        if self.outbound_only {
            clauses.push("outbound".to_string());
        }
        let mut transports: Vec<String> = Vec::new();
        if !self.tcp_ports.is_empty() {
            let ports: Vec<String> = self
                .tcp_ports
                .iter()
                .map(|p| format!("tcp.DstPort == {p}"))
                .collect();
            transports.push(format!("(tcp and ({}))", ports.join(" or ")));
        }
        if self.include_udp {
            transports.push("(udp and udp.DstPort == 443)".to_string());
        }
        clauses.push(format!("({})", transports.join(" or ")));
        // Never observe loopback: local servers are not downloads and
        // this avoids feedback with JDM's own local IPC.
        clauses.push("!loopback".to_string());
        Ok(clauses.join(" and "))
    }
}

/// `WINDIVERT_ADDRESS`: 64-byte opaque struct filled by WinDivertRecv.
/// Accessors follow the documented bit layout (Timestamp i64, then a
/// u32 of bitfields: Layer:8 Event:8 Sniffed:1 Outbound:1 Loopback:1
/// Impostor:1 IPv6:1 ...). Layout must be re-verified on real Windows.
#[derive(Clone, Copy)]
// BUG-NET-01: WINDIVERT_ADDRESS starts with an INT64 field, so the
// buffer must be 8-byte aligned like the native struct on x64.
#[repr(C, align(8))]
pub struct Address(pub [u8; 64]);

impl Default for Address {
    fn default() -> Self {
        Self([0u8; 64])
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Address")
            .field("layer", &self.layer())
            .field("outbound", &self.outbound())
            .field("loopback", &self.loopback())
            .field("ipv6", &self.ipv6())
            .finish()
    }
}

impl Address {
    fn bits(&self) -> u32 {
        u32::from_ne_bytes([self.0[8], self.0[9], self.0[10], self.0[11]])
    }
    pub fn timestamp(&self) -> i64 {
        i64::from_ne_bytes(self.0[0..8].try_into().unwrap_or([0; 8]))
    }
    pub fn layer(&self) -> u8 {
        (self.bits() & 0xff) as u8
    }
    pub fn sniffed(&self) -> bool {
        self.bits() >> 16 & 1 == 1
    }
    pub fn outbound(&self) -> bool {
        self.bits() >> 17 & 1 == 1
    }
    pub fn loopback(&self) -> bool {
        self.bits() >> 18 & 1 == 1
    }
    pub fn ipv6(&self) -> bool {
        self.bits() >> 20 & 1 == 1
    }
}

// ---- Platform backends -----------------------------------------------------

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::raw::{c_char, c_void};

    type Handle = *mut c_void;
    type WinDivertOpen = unsafe extern "system" fn(*const c_char, i32, i16, u64) -> Handle;
    type WinDivertRecv =
        unsafe extern "system" fn(Handle, *mut u8, u32, *mut u32, *mut Address) -> i32;
    type WinDivertSend =
        unsafe extern "system" fn(Handle, *const u8, u32, *mut u32, *const Address) -> i32;
    type WinDivertClose = unsafe extern "system" fn(Handle) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    struct Dll {
        module: *mut c_void,
        open: WinDivertOpen,
        recv: WinDivertRecv,
        send: WinDivertSend,
        close: WinDivertClose,
    }

    // The DLL handle and function pointers are process-wide and only
    // called through &self; Session owns the WinDivert handle.
    unsafe impl Send for Dll {}

    impl Drop for Dll {
        fn drop(&mut self) {
            unsafe { FreeLibrary(self.module) };
        }
    }

    fn load_dll() -> Result<Dll, NetmonError> {
        // Search order is the standard Windows one; the installer places
        // WinDivert.dll + WinDivert64.sys beside the app/helper exe.
        let name: Vec<u16> = "WinDivert.dll\0".encode_utf16().collect();
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        if module.is_null() {
            let os_error = unsafe { GetLastError() };
            return Err(NetmonError::DriverUnavailable(format!(
                "WinDivert.dll not loadable (Windows error {os_error}); \
                 extension + clipboard capture remain active"
            )));
        }
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let cname = CString::new($name).unwrap();
                let ptr = unsafe { GetProcAddress(module, cname.as_ptr()) };
                if ptr.is_null() {
                    unsafe { FreeLibrary(module) };
                    return Err(NetmonError::DriverUnavailable(format!(
                        "WinDivert.dll is missing export {}",
                        $name
                    )));
                }
                unsafe { std::mem::transmute::<*mut c_void, $ty>(ptr) }
            }};
        }
        Ok(Dll {
            module,
            open: sym!("WinDivertOpen", WinDivertOpen),
            recv: sym!("WinDivertRecv", WinDivertRecv),
            send: sym!("WinDivertSend", WinDivertSend),
            close: sym!("WinDivertClose", WinDivertClose),
        })
    }

    pub fn probe() -> Availability {
        match load_dll() {
            Ok(_dll) => Availability::DllPresent,
            Err(NetmonError::DriverUnavailable(reason)) => Availability::DriverUnavailable(reason),
            Err(e) => Availability::DriverUnavailable(e.to_string()),
        }
    }

    pub struct Session {
        dll: Dll,
        handle: Handle,
    }

    unsafe impl Send for Session {}

    impl Session {
        pub fn open(spec: &FilterSpec) -> Result<Self, NetmonError> {
            let filter = spec.to_filter_string()?;
            let dll = load_dll()?;
            let c_filter = CString::new(filter)
                .map_err(|_| NetmonError::InvalidFilter("NUL byte in filter".into()))?;
            // Priority 0, observe-only flags: never block user traffic.
            let handle = unsafe {
                (dll.open)(
                    c_filter.as_ptr(),
                    Layer::Network as i32,
                    0,
                    flags::JDM_OBSERVE,
                )
            };
            if handle.is_null() || handle as isize == -1 {
                let os_error = unsafe { GetLastError() };
                return Err(NetmonError::OpenFailed { os_error });
            }
            Ok(Self { dll, handle })
        }

        /// Blocking receive of one packet into `buf`.
        /// Returns (bytes written, address metadata).
        pub fn recv_packet(&self, buf: &mut [u8]) -> Result<(usize, Address), NetmonError> {
            let mut read_len: u32 = 0;
            let mut address = Address::default();
            let ok = unsafe {
                (self.dll.recv)(
                    self.handle,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut read_len,
                    &mut address,
                )
            };
            if ok == 0 {
                let os_error = unsafe { GetLastError() };
                return Err(NetmonError::RecvFailed { os_error });
            }
            Ok(((read_len as usize).min(buf.len()), address))
        }

        /// Re-inject a packet. Not used in observe mode (SNIFF copies are
        /// not reinjected); kept for completeness of the FFI surface.
        pub fn send_packet(&self, packet: &[u8], address: &Address) -> Result<usize, NetmonError> {
            let mut sent_len: u32 = 0;
            let ok = unsafe {
                (self.dll.send)(
                    self.handle,
                    packet.as_ptr(),
                    packet.len() as u32,
                    &mut sent_len,
                    address,
                )
            };
            if ok == 0 {
                let os_error = unsafe { GetLastError() };
                return Err(NetmonError::RecvFailed { os_error });
            }
            Ok(sent_len as usize)
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { (self.dll.close)(self.handle) };
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn probe() -> Availability {
        Availability::UnsupportedPlatform
    }

    /// Honest stub: same API, always explains why it cannot run here.
    pub struct Session {
        _private: (),
    }

    impl Session {
        pub fn open(spec: &FilterSpec) -> Result<Self, NetmonError> {
            // Validate the filter first so callers get the same errors
            // on every platform.
            spec.to_filter_string()?;
            Err(NetmonError::UnsupportedPlatform)
        }
        pub fn recv_packet(&self, _buf: &mut [u8]) -> Result<(usize, Address), NetmonError> {
            Err(NetmonError::UnsupportedPlatform)
        }
        pub fn send_packet(
            &self,
            _packet: &[u8],
            _address: &Address,
        ) -> Result<usize, NetmonError> {
            Err(NetmonError::UnsupportedPlatform)
        }
    }
}

pub use imp::Session;

/// Check whether the WinDivert DLL is present without opening a handle
/// (no elevation needed). The UI shows this honestly; a missing driver
/// must never break extension/clipboard capture.
pub fn probe() -> Availability {
    imp::probe()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_string_default_and_validation() {
        let filter = FilterSpec::default().to_filter_string().unwrap();
        assert_eq!(
            filter,
            "outbound and ((tcp and (tcp.DstPort == 80 or tcp.DstPort == 443))) and !loopback"
        );
        let spec = FilterSpec {
            outbound_only: false,
            tcp_ports: vec![8080],
            include_udp: true,
        };
        let filter = spec.to_filter_string().unwrap();
        assert!(filter.contains("tcp.DstPort == 8080"));
        assert!(filter.contains("udp.DstPort == 443"));
        assert!(FilterSpec {
            outbound_only: true,
            tcp_ports: vec![],
            include_udp: false,
        }
        .to_filter_string()
        .is_err());
        assert!(FilterSpec {
            outbound_only: true,
            tcp_ports: vec![0],
            include_udp: false,
        }
        .to_filter_string()
        .is_err());
    }

    #[test]
    fn address_bit_layout() {
        let mut address = Address::default();
        // Layer 0, Sniffed+Outbound+IPv6 bits set.
        let bits: u32 = (1 << 16) | (1 << 17) | (1 << 20);
        address.0[8..12].copy_from_slice(&bits.to_ne_bytes());
        assert_eq!(address.layer(), 0);
        assert!(address.sniffed() && address.outbound() && address.ipv6());
        assert!(!address.loopback());
    }

    #[cfg(not(windows))]
    #[test]
    fn stub_is_honest_on_non_windows() {
        assert_eq!(probe(), Availability::UnsupportedPlatform);
        match Session::open(&FilterSpec::default()) {
            Err(NetmonError::UnsupportedPlatform) => {}
            other => panic!("expected UnsupportedPlatform, got {:?}", other.map(|_| ())),
        }
    }
}
