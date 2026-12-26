use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};
use wayland_client::protocol::wl_registry;

pub type Request = (u32, u16, Vec<u32>);

fn word(bytes: &[u8]) -> u32 {
    u32::from_ne_bytes(bytes.try_into().unwrap())
}

pub fn text(text: &str) -> Vec<u32> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize((text.len() + 1).next_multiple_of(4), 0);
    std::iter::once(text.len() as u32 + 1).chain(bytes.chunks_exact(4).map(word)).collect()
}

pub fn emit(mut socket: &UnixStream, object: u32, opcode: u16, arguments: &[u32]) {
    let size = 8 + 4 * arguments.len() as u32;
    let words = [object, size << 16 | u32::from(opcode)];
    let message: Vec<u8> = words.iter().chain(arguments).flat_map(|word| word.to_ne_bytes()).collect();
    socket.write_all(&message).unwrap();
}

pub fn announce(socket: &UnixStream, registry: u32, name: u32, interface: &str, version: u32) {
    emit(socket, registry, wl_registry::EVT_GLOBAL_OPCODE, &[&[name], text(interface).as_slice(), &[version]].concat());
}

pub fn receive(socket: &mut UnixStream) -> Option<Request> {
    let mut header = [0; 8];
    socket.read_exact(&mut header).ok()?;
    let (object, size, opcode) = (word(&header[..4]), word(&header[4..]) >> 16, word(&header[4..]) as u16);
    let mut body = vec![0; size as usize - 8];
    socket.read_exact(&mut body).ok()?;
    Some((object, opcode, body.chunks_exact(4).map(word).collect()))
}
