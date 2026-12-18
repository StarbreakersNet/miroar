//! The network interface the host sends through, what it discarded, and the networks the firewall
//! guards as public.

use std::net::IpAddr;

use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterfaceEx, GetIfEntry2, MIB_IF_ROW2};
use windows::Win32::NetworkManagement::WindowsFirewall::{INetFwPolicy2, NET_FW_PROFILE2_PUBLIC, NetFwPolicy2};
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PUBLIC, NetworkListManager,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};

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

/// Connected networks that Windows treats as public while its firewall guards that profile. Windows
/// asks to allow an app on private networks only by default, so clients there time out.
pub fn public_networks() -> Vec<String> {
    // Its own thread: the caller may be the window's thread, already in another COM apartment.
    std::thread::scope(|scope| scope.spawn(query_public_networks).join().unwrap_or_default())
}

fn query_public_networks() -> Vec<String> {
    // SAFETY: this thread is new and enters the MTA once; it leaves it below.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return Vec::new();
    }
    let names = public_network_names().unwrap_or_else(|error| {
        log::debug!("Cannot read the network profiles: {error}");
        Vec::new()
    });
    // SAFETY: paired with this thread's successful CoInitializeEx; its COM objects are released.
    unsafe { CoUninitialize() };
    names
}

fn public_network_names() -> windows::core::Result<Vec<String>> {
    // SAFETY: COM is initialized on this thread, and the objects stay on it.
    let policy: INetFwPolicy2 = unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)? };
    // SAFETY: `policy` is a live firewall policy object.
    if !unsafe { policy.get_FirewallEnabled(NET_FW_PROFILE2_PUBLIC)? }.as_bool() {
        return Ok(Vec::new());
    }
    // SAFETY: COM is initialized on this thread, and the objects stay on it.
    let manager: INetworkListManager = unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)? };
    // SAFETY: `manager` is a live network list manager.
    let networks = unsafe { manager.GetNetworks(NLM_ENUM_NETWORK_CONNECTED)? };
    let mut names = Vec::new();
    loop {
        let mut slot = [None];
        // SAFETY: `slot` has room for the one network asked for; S_FALSE at the end leaves it empty.
        unsafe { networks.Next(&mut slot, None)? };
        let Some(network) = slot[0].take() else {
            return Ok(names);
        };
        // SAFETY: `network` is a live network from the enumeration.
        if unsafe { network.GetCategory()? } == NLM_NETWORK_CATEGORY_PUBLIC {
            // SAFETY: as above.
            names.push(String::from_utf16_lossy(&unsafe { network.GetName()? }));
        }
    }
}
