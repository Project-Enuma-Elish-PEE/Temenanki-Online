//! Temenanki server: carrega um mundo `.bin` do Enki e transmite para os
//! clientes em chunks, sob demanda (o mundo inteiro nunca vai de uma vez).
//!
//! Protocolo TCP binário, little-endian, versão 1:
//!
//! ```text
//! cliente -> servidor
//!   HELLO:   b"TMNK" u16 versao
//!   REQ:     u8 1  i32 cx  i32 cz  u16 passo     (passo = LOD: 1, 2, 4...)
//!   QUIT:    u8 2
//!
//! servidor -> cliente
//!   WORLD:   u8 10  u16 versao  u32 n  f32 mundo  f32 mar  u32 chunk
//!            f32 spawn_x  f32 spawn_z
//!   CHUNK:   u8 11  i32 cx  i32 cz  u16 passo  u16 g
//!            g*g f32 altura · g*g f32 agua · g*g f32 rio
//!            g*g u8[3] cor · g*g u8 mascara
//!   ERR:     u8 255  u16 tam  bytes
//! ```
//!
//! O chunk tem `g = chunk + 1` vértices por lado; nas bordas do mundo o índice
//! é limitado a `n-1` (o cliente monta a malha do mesmo jeito).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use enki::terrain::World;

const PROTO: u16 = 1;
const CMD_REQ: u8 = 1;
const CMD_QUIT: u8 = 2;
const MSG_WORLD: u8 = 10;
const MSG_CHUNK: u8 = 11;
const MSG_ERR: u8 = 255;

fn main() {
    let mut world_file: Option<String> = None;
    let mut bind = "0.0.0.0".to_string();
    let mut port: u16 = 7777;
    let mut chunk: usize = 64;

    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--world-file" | "--world" => world_file = Some(v),
            "--bind" => bind = v,
            "--port" => port = v.parse().unwrap_or(7777),
            "--chunk" => chunk = v.parse().unwrap_or(64).clamp(8, 512),
            "--help" | "-h" => {
                usage();
                return;
            }
            other => {
                eprintln!("[server] opção desconhecida: {other}");
                usage();
                std::process::exit(2);
            }
        }
        i += 2;
    }
    let Some(path) = world_file else {
        usage();
        std::process::exit(2);
    };

    let t0 = std::time::Instant::now();
    let world = match enki::persist::load_file(&path) {
        Ok(w) => Arc::new(w),
        Err(e) => {
            eprintln!("[server] não consegui carregar {path}: {e}");
            std::process::exit(1);
        }
    };
    let (sx, sz) = enki::terrain::find_spawn(&world);
    eprintln!(
        "[server] mundo {0}x{0} · {1:.0} m · carregado em {2:.1}s · spawn ({sx:.0}, {sz:.0})",
        world.n,
        world.world,
        t0.elapsed().as_secs_f32()
    );

    let listener = match TcpListener::bind((bind.as_str(), port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[server] não consegui abrir {bind}:{port}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("[server] ouvindo em {bind}:{port} · chunk {chunk} · protocolo v{PROTO}");
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let w = world.clone();
                std::thread::spawn(move || {
                    let peer = stream.peer_addr().map(|a| a.to_string()).unwrap_or_default();
                    eprintln!("[server] cliente {peer} conectou");
                    if let Err(e) = serve(stream, &w, chunk, sx, sz) {
                        eprintln!("[server] cliente {peer}: {e}");
                    }
                    eprintln!("[server] cliente {peer} saiu");
                });
            }
            Err(e) => eprintln!("[server] conexão falhou: {e}"),
        }
    }
}

fn usage() {
    eprintln!(
        "uso: temenanki-server --world-file <mundo.bin> [--bind 0.0.0.0] [--port 7777] [--chunk 64]"
    );
}

fn serve(mut s: TcpStream, w: &World, chunk: usize, sx: f32, sz: f32) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    // HELLO
    let mut magic = [0u8; 4];
    let mut ver = [0u8; 2];
    s.read_exact(&mut magic)?;
    s.read_exact(&mut ver)?;
    if &magic != b"TMNK" {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "handshake inválido"));
    }
    let client_ver = u16::from_le_bytes(ver);
    if client_ver != PROTO {
        let msg = format!("protocolo {client_ver} não suportado (servidor: {PROTO})");
        let mut out = vec![MSG_ERR];
        out.extend((msg.len() as u16).to_le_bytes());
        out.extend(msg.as_bytes());
        s.write_all(&out)?;
        return Ok(());
    }

    // WORLD
    let mut out = Vec::with_capacity(32);
    out.push(MSG_WORLD);
    out.extend(PROTO.to_le_bytes());
    out.extend((w.n as u32).to_le_bytes());
    out.extend(w.world.to_le_bytes());
    out.extend(w.sea.to_le_bytes());
    out.extend((chunk as u32).to_le_bytes());
    out.extend(sx.to_le_bytes());
    out.extend(sz.to_le_bytes());
    s.write_all(&out)?;

    let mut buf = Vec::new();
    loop {
        let mut cmd = [0u8; 1];
        if s.read_exact(&mut cmd).is_err() {
            return Ok(()); // cliente fechou
        }
        match cmd[0] {
            CMD_REQ => {
                let mut b = [0u8; 10];
                s.read_exact(&mut b)?;
                let cx = i32::from_le_bytes(b[0..4].try_into().unwrap());
                let cz = i32::from_le_bytes(b[4..8].try_into().unwrap());
                let step = u16::from_le_bytes(b[8..10].try_into().unwrap()).max(1) as usize;
                match build_chunk(w, cx, cz, step, chunk, &mut buf) {
                    Some(()) => s.write_all(&buf)?,
                    None => {
                        let msg = format!("chunk fora do mundo: ({cx}, {cz}) passo {step}");
                        let mut e = vec![MSG_ERR];
                        e.extend((msg.len() as u16).to_le_bytes());
                        e.extend(msg.as_bytes());
                        s.write_all(&e)?;
                    }
                }
            }
            CMD_QUIT => return Ok(()),
            other => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("comando desconhecido: {other}"),
                ))
            }
        }
    }
}

/// Monta o pacote do chunk em `out`. `None` se o chunk está fora do mundo.
fn build_chunk(w: &World, cx: i32, cz: i32, step: usize, chunk: usize, out: &mut Vec<u8>) -> Option<()> {
    let n = w.n;
    let g = chunk + 1;
    let span = chunk.checked_mul(step)?;
    let max_c = ((n - 1) as f32 / span as f32).ceil() as i32;
    if cx < 0 || cz < 0 || cx >= max_c || cz >= max_c {
        return None;
    }
    let base_i = cx as usize * span;
    let base_j = cz as usize * span;

    out.clear();
    out.push(MSG_CHUNK);
    out.extend(cx.to_le_bytes());
    out.extend(cz.to_le_bytes());
    out.extend((step as u16).to_le_bytes());
    out.extend((g as u16).to_le_bytes());

    // índice limitado nas bordas, igual ao cliente
    let idx = |b: usize, a: usize| {
        let i = (base_i + a * step).min(n - 1);
        let j = (base_j + b * step).min(n - 1);
        j * n + i
    };
    for b in 0..g {
        for a in 0..g {
            out.extend(w.height[idx(b, a)].to_le_bytes());
        }
    }
    for b in 0..g {
        for a in 0..g {
            out.extend(w.water[idx(b, a)].to_le_bytes());
        }
    }
    for b in 0..g {
        for a in 0..g {
            out.extend(w.river[idx(b, a)].to_le_bytes());
        }
    }
    for b in 0..g {
        for a in 0..g {
            out.extend_from_slice(&w.color[idx(b, a)]);
        }
    }
    for b in 0..g {
        for a in 0..g {
            out.push(w.mask[idx(b, a)]);
        }
    }
    Some(())
}
