//! macOS network: counters (`netstat -s -p udp` and `netstat -i` read without a process), and
//! sockets held to one interface.

use std::ffi::CStr;
use std::io;
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::ptr;

use socket2::SockRef;

use crate::network::Binding;
use crate::receive_drops::ReceiveDrops;

/// Position of `udps_fullsock` in `struct udpstat` (netinet/udp_var.h), whose fields are all `u_int32_t`.
const UDP_FULL_SOCKET_FIELD: usize = 6;

pub fn receive_drops() -> Option<ReceiveDrops> {
    Some(ReceiveDrops { socket_full: udp_full_socket()?, interfaces: interface_input_drops()? })
}

fn udp_full_socket() -> Option<u64> {
    let mut stats = [0u32; 64];
    let mut len = size_of_val(&stats);
    let name = c"net.inet.udp.stats";
    // SAFETY: `stats` is writable for `len` bytes, and the system writes at most `len` back.
    let result = unsafe { libc::sysctlbyname(name.as_ptr(), stats.as_mut_ptr().cast(), &mut len, ptr::null_mut(), 0) };
    (result == 0 && len > UDP_FULL_SOCKET_FIELD * 4).then(|| u64::from(stats[UDP_FULL_SOCKET_FIELD]))
}

fn interface_input_drops() -> Option<u64> {
    let mut list = ptr::null_mut();
    // SAFETY: on success, `list` points to a list that stays valid until `freeifaddrs`.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut total = 0u64;
    let mut entry = list;
    while !entry.is_null() {
        // SAFETY: `entry` is a node of the list returned by `getifaddrs`, not yet freed.
        let current = unsafe { &*entry };
        total += link_drops(current).unwrap_or(0);
        entry = current.ifa_next;
    }
    // SAFETY: `list` comes from `getifaddrs` and is freed once.
    unsafe { libc::freeifaddrs(list) };
    Some(total)
}

/// The link-level entry of an interface carries its `if_data`; loopback is left out.
fn link_drops(entry: &libc::ifaddrs) -> Option<u64> {
    if entry.ifa_addr.is_null() || entry.ifa_data.is_null() || entry.ifa_name.is_null() {
        return None;
    }
    // SAFETY: `ifa_addr` and `ifa_name` are non-null pointers of a live `getifaddrs` entry.
    let (family, name) = unsafe { (i32::from((*entry.ifa_addr).sa_family), CStr::from_ptr(entry.ifa_name)) };
    if family != libc::AF_LINK || name.to_bytes().starts_with(b"lo") {
        return None;
    }
    // SAFETY: for an AF_LINK entry, `ifa_data` points to the interface's `if_data`.
    let data = unsafe { &*entry.ifa_data.cast::<libc::if_data>() };
    Some(u64::from(data.ifi_iqdrops) + u64::from(data.ifi_ierrors))
}

/// `IP_BOUND_IF`: the socket only sends and receives through this interface.
pub fn hold_to_interface(socket: &SockRef<'_>, binding: Binding) -> io::Result<()> {
    let Some(index) = binding.index.and_then(NonZeroU32::new) else {
        return Ok(());
    };
    match binding.address {
        IpAddr::V4(_) => socket.bind_device_by_index_v4(Some(index)),
        IpAddr::V6(_) => socket.bind_device_by_index_v6(Some(index)),
    }
}
