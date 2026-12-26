//! Names on a PlayStation 5: the console's own name lookup is refused to a title, so the title's `getaddrinfo`
//! (tools/ps5/title/net.c) asks here, and here the servers of the console's network settings.
use std::ffi::{CStr, c_char, c_int};
use std::net::{Ipv4Addr, SocketAddr};

/// Room for an address as text, as the console writes it.
type Text = [c_char; 16];

unsafe extern "C" {
    /// tools/ps5/title/net.c: the servers of the console's settings; how many.
    fn title_name_servers(servers: *mut Text, room: c_int) -> c_int;
}

/// Asked only when the console names none, or none of its own answers.
const PUBLIC: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)];

pub(super) fn name_servers() -> Vec<SocketAddr> {
    let mut found: [Text; 2] = [[0; 16]; 2];
    // SAFETY: room for two, as said.
    let count = unsafe { title_name_servers(found.as_mut_ptr(), 2) };
    let count = usize::try_from(count).unwrap_or(0).min(found.len());
    let own = found[..count].iter().filter_map(|text| {
        let text: Vec<u8> = text.iter().map(|c| c.cast_unsigned()).collect();
        let text = CStr::from_bytes_until_nul(&text).ok()?.to_str().ok()?;
        text.parse::<Ipv4Addr>()
            .ok()
            .filter(|ip| !ip.is_unspecified())
    });
    let mut servers: Vec<Ipv4Addr> = own.collect();
    for server in PUBLIC {
        if !servers.contains(&server) {
            servers.push(server);
        }
    }
    servers
        .into_iter()
        .map(|ip| SocketAddr::new(ip.into(), 53))
        .collect()
}

/// The addresses of `name`, up to `room`: how many, or -1 when no server answered. Of a `numeric` name only the
/// address it is.
///
/// # Safety
/// `name` is a C string, and `addresses` has room for `room`.
#[unsafe(no_mangle)]
unsafe extern "C" fn title_lookup(
    name: *const c_char,
    addresses: *mut [u8; 4],
    room: c_int,
    numeric: c_int,
) -> c_int {
    // SAFETY: the caller's.
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return 0;
    };
    let found = match name.parse() {
        Ok(address) => vec![address],
        Err(_) if numeric != 0 => Vec::new(),
        Err(_) => {
            let servers = name_servers();
            let ask = |_| super::dns::query_addresses(name, &servers, super::dns::SERVER_TIMEOUT);
            // A lost packet is asked for again.
            let Some(found) = (0..2).find_map(ask) else {
                log::warn!("Horizon: no name server answered: {servers:?}");
                return -1;
            };
            found
        }
    };
    let room = usize::try_from(room).unwrap_or(0);
    let mut count = 0;
    for address in found.iter().take(room) {
        // SAFETY: fewer than `room` before it.
        unsafe { addresses.add(count).write(address.octets()) };
        count += 1;
    }
    count as c_int
}
