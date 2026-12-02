#!/usr/bin/env python3
"""Host TN3270 simulado (ISPF-like) para testar os clientes."""
import socket, sys, threading

IAC, DONT, DO, WONT, WILL, SB, SE, EOR = 255, 254, 253, 252, 251, 250, 240, 239
TTYPE, BINARY, OEOR = 24, 0, 25
CT = [0x40,0xC1,0xC2,0xC3,0xC4,0xC5,0xC6,0xC7,0xC8,0xC9,0x4A,0x4B,0x4C,0x4D,0x4E,0x4F,
      0x50,0xD1,0xD2,0xD3,0xD4,0xD5,0xD6,0xD7,0xD8,0xD9,0x5A,0x5B,0x5C,0x5D,0x5E,0x5F,
      0x60,0x61,0xE2,0xE3,0xE4,0xE5,0xE6,0xE7,0xE8,0xE9,0x6A,0x6B,0x6C,0x6D,0x6E,0x6F,
      0xF0,0xF1,0xF2,0xF3,0xF4,0xF5,0xF6,0xF7,0xF8,0xF9,0x7A,0x7B,0x7C,0x7D,0x7E,0x7F]
BIG = '--big' in sys.argv
COLS = 80

def addr(a): return bytes([CT[(a >> 6) & 0x3F], CT[a & 0x3F]])
def sba(r, c): return bytes([0x11]) + addr(r * COLS + c)
def e(s): return s.encode('cp037')
def sf(attr): return bytes([0x1D, attr])
def sfe(attr, color): return bytes([0x29, 2, 0xC0, attr, 0x42, color])

def decode_addr(b1, b2):
    return ((b1 & 0x3F) << 8 | b2) if (b1 & 0xC0) == 0 else ((b1 & 0x3F) << 6 | (b2 & 0x3F))

def screen(msg=""):
    rows = 32 if BIG else 24
    d = bytearray([0xF5, 0xC3])  # EW, WCC reset+restore+resetMDT
    d += sba(0, 0) + sfe(0x60, 0xF7) + e(" Menu  Utilities  Compilers  Options  Status  Help")
    d += sba(1, 0) + sfe(0x60, 0xF1) + bytes([0x3C]) + addr(2 * COLS - 1) + e("-")
    d += sba(2, 30) + sfe(0x60, 0xF1) + e("ISPF Primary Option Menu")
    opts = [("0", "Settings", "Terminal and user parameters"), ("1", "View", "Display source data or listings"),
            ("2", "Edit", "Create or change source data"), ("3", "Utilities", "Perform utility functions"),
            ("6", "Command", "Enter TSO commands")]
    for i, (n, name, desc) in enumerate(opts):
        d += sba(5 + i, 1) + sfe(0x60, 0xF7) + e(n) + sfe(0x60, 0xF5) + e(name.ljust(12)) + sfe(0x60, 0xF4) + e(desc)
    d += sba(5, 55) + sfe(0x60, 0xF5) + e("User ID . : EDUARDO")
    d += sba(6, 55) + sfe(0x60, 0xF5) + e("Terminal. : 3278")
    if msg:
        d += sba(12, 1) + sfe(0x68, 0xF6) + e(msg)
    # ISPF escreve primeiro o rodapé e só depois a linha de comando e o IC
    d += sba(rows - 2, 1) + sfe(0x60, 0xF1) + e("F1=Help  F3=Exit  F10=Actions  F12=Cancel")
    d += sba(3, 0) + sfe(0x60, 0xF4) + e("Option ===>") + sfe(0x40, 0xF5) + bytes([0x13])
    d += sba(3, 70) + sfe(0x60, 0xF4)
    return bytes(d)

def send_record(conn, data):
    conn.sendall(bytes(data).replace(b'\xff', b'\xff\xff') + bytes([IAC, EOR]))

def read_record(conn, buf):
    while True:
        i = buf.find(bytes([IAC, EOR]))
        if i >= 0:
            rec = bytes(buf[:i]).replace(b'\xff\xff', b'\xff'); del buf[:i + 2]; return rec
        chunk = conn.recv(4096)
        if not chunk: return None
        buf += chunk

def strip_telnet(conn, buf, seconds=0.5):
    conn.settimeout(seconds)
    try:
        while True:
            chunk = conn.recv(4096)
            if not chunk: break
            buf += chunk
    except socket.timeout: pass
    conn.settimeout(None)
    # descarta respostas de negociação (IAC WILL/DO x, SB...SE)
    out = bytearray(); i = 0
    while i < len(buf):
        if buf[i] == IAC and i + 1 < len(buf) and buf[i+1] in (WILL, WONT, DO, DONT): i += 3; continue
        if buf[i] == IAC and i + 1 < len(buf) and buf[i+1] == SB:
            j = buf.find(bytes([IAC, SE]), i); print("  SB:", bytes(buf[i+2:j])); i = j + 2; continue
        out.append(buf[i]); i += 1
    buf[:] = out

def handle(conn):
    buf = bytearray()
    conn.sendall(bytes([IAC, DO, TTYPE, IAC, SB, TTYPE, 1, IAC, SE]))
    conn.sendall(bytes([IAC, DO, OEOR, IAC, WILL, OEOR, IAC, DO, BINARY, IAC, WILL, BINARY]))
    strip_telnet(conn, buf)
    send_record(conn, bytes([0xF3, 0x00, 0x05, 0x01, 0xFF, 0x02]))   # Read Partition Query
    rec = read_record(conn, buf); print("  query reply codes:", [hex(rec[i]) for i in range(4, len(rec)) if rec[i-1] == 0x81][:8])
    send_record(conn, screen())
    while True:
        rec = read_record(conn, buf)
        if rec is None: break
        aid = rec[0]
        fields = []; i = 3
        while i < len(rec):
            if rec[i] == 0x11:
                fields.append((decode_addr(rec[i+1], rec[i+2]), bytearray())); i += 3
            else:
                if fields: fields[-1][1].append(rec[i])
                i += 1
        typed = " | ".join(f"@{a}:{bytes(t).decode('cp037')}" for a, t in fields)
        print(f"  AID {aid:02X} cursor={decode_addr(rec[1], rec[2]) if len(rec) > 2 else '-'} fields: {typed}")
        if aid == 0xF3:  # PF3
            send_record(conn, bytes([0xF5, 0xC2]) + sba(10, 30) + e("Goodbye"))
            conn.close(); break
        names = {0x7D: "ENTER", 0xF1: "PF1", 0x6C: "PA1", 0x6D: "CLEAR", 0xC1: "PF13"}
        send_record(conn, screen(f"Received {names.get(aid, hex(aid))}: {typed or '(no data)'}"))

srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 3270)); srv.listen()
print("fake host listening", srv.getsockname(), "BIG" if BIG else ""); sys.stdout.flush()
while True:
    c, _ = srv.accept(); print("client connected"); sys.stdout.flush()
    threading.Thread(target=handle, args=(c,), daemon=True).start()
