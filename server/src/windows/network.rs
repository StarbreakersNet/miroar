//! The network interface the host sends through, and what it discarded.

use std::net::IpAddr;

use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterfaceEx, GetIfEntry2, MIB_IF_ROW2};

use crate::network::InterfaceCounters;

pub fn interface_toward(peer: IpAddr) -> Option<InterfaceCounters> {
    let address = socket2::SockAddr::from(std::net::SocketAddr::new(peer, 0));
    let mut index = 0u32;
    // SAFETY: `address` is a valid socket address that outlives the call, `index` is writable.
    if unsafe { GetBestInterfaceEx(address.as_ptr().cast(), &mut index) } != NO_ERROR.0 {
        return None;
    }
    let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
    // SAFETY: `row` is a writable MIB_IF_ROW2 whose InterfaceIndex selects the interface.
    if unsafe { GetIfEntry2(&mut row) } != NO_ERROR {
        return None;
    }
    let name_len = row.Description.iter().position(|&unit| unit == 0).unwrap_or(row.Description.len());
    Some(InterfaceCounters {
        name: String::from_utf16_lossy(&row.Description[..name_len]),
        link_mbps: row.TransmitLinkSpeed / 1_000_000,
        out_discards: row.OutDiscards,
        out_errors: row.OutErrors,
    })
}
