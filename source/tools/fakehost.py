#!/usr/bin/env python3
"""Host TN3270 simulado (ISPF-like) para testar os clientes."""
import re, socket, sys, threading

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


# ---------------------------------------------------------------- IND$FILE (DFT) simulado
ASC2FT = [0, 1, 2, 3, 55, 45, 46, 47, 22, 5, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 60, 61, 50, 38, 24, 25, 63, 39, 28, 29, 30, 31, 64, 90, 127, 123, 91, 108, 80, 125, 77, 93, 92, 78, 107, 96, 75, 97, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 122, 94, 76, 126, 110, 111, 124, 193, 194, 195, 196, 197, 198, 199, 200, 201, 209, 210, 211, 212, 213, 214, 215, 216, 217, 226, 227, 228, 229, 230, 231, 232, 233, 74, 224, 79, 95, 109, 121, 129, 130, 131, 132, 133, 134, 135, 136, 137, 145, 146, 147, 148, 149, 150, 151, 152, 153, 162, 163, 164, 165, 166, 167, 168, 169, 192, 106, 208, 161, 7, 32, 33, 34, 35, 36, 21, 6, 23, 40, 41, 42, 43, 44, 9, 10, 27, 48, 49, 26, 51, 52, 53, 54, 8, 56, 57, 58, 59, 4, 20, 62, 225, 65, 66, 67, 68, 69, 70, 71, 72, 73, 81, 82, 83, 84, 85, 86, 87, 88, 89, 98, 99, 100, 101, 102, 103, 104, 105, 112, 113, 114, 115, 116, 117, 118, 119, 120, 128, 138, 139, 140, 141, 142, 143, 144, 154, 155, 156, 157, 158, 159, 160, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 202, 203, 204, 205, 206, 207, 218, 219, 220, 221, 222, 223, 234, 235, 236, 237, 238, 239, 250, 251, 252, 253, 254, 255]
FT2ASC = [0, 1, 2, 3, 156, 9, 134, 127, 151, 141, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 157, 133, 8, 135, 24, 25, 146, 143, 28, 29, 30, 31, 128, 129, 130, 131, 132, 0, 23, 27, 136, 137, 138, 139, 140, 5, 6, 7, 144, 145, 22, 147, 148, 149, 150, 4, 152, 153, 154, 155, 20, 21, 158, 26, 32, 160, 161, 162, 163, 164, 165, 166, 167, 168, 91, 46, 60, 40, 43, 93, 38, 169, 170, 171, 172, 173, 174, 175, 176, 177, 33, 36, 42, 41, 59, 94, 45, 47, 178, 179, 180, 181, 182, 183, 184, 185, 124, 44, 37, 95, 62, 63, 186, 187, 188, 189, 190, 191, 192, 193, 194, 96, 58, 35, 64, 39, 61, 34, 195, 97, 98, 99, 100, 101, 102, 103, 104, 105, 196, 197, 198, 199, 200, 201, 202, 106, 107, 108, 109, 110, 111, 112, 113, 114, 203, 204, 205, 206, 207, 208, 209, 126, 115, 116, 117, 118, 119, 120, 121, 122, 210, 211, 212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224, 225, 226, 227, 228, 229, 230, 231, 123, 65, 66, 67, 68, 69, 70, 71, 72, 73, 232, 233, 234, 235, 236, 237, 125, 74, 75, 76, 77, 78, 79, 80, 81, 82, 238, 239, 240, 241, 242, 243, 92, 159, 83, 84, 85, 86, 87, 88, 89, 90, 244, 245, 246, 247, 248, 249, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 250, 251, 252, 253, 254, 255]
# "Data sets" do host (registos EBCDIC)
DATASETS = {
    "EDUARDO.JCL(HELLO)": [e(l) for l in ["//HELLO    JOB (ACCT),'EDUARDO',CLASS=A,MSGCLASS=X",
                                          "//STEP1    EXEC PGM=IEBGENER",
                                          "//SYSUT1   DD *", "OLA MUNDO - ACAO E CORACAO", "/*",
                                          "//SYSUT2   DD SYSOUT=*", "//SYSPRINT DD DUMMY", "//SYSIN    DD DUMMY"]],
}

def ft_sf(body):
    return (len(body) + 2).to_bytes(2, 'big') + body

def ft_open(name, long=False):
    body = bytes([0xD0, 0x00, 0x12, 0x01, 0x06, 0x01, 0x01, 0x04, 0x03, 0x0a, 0x0a, 0x00])
    body += bytes([0x01, 0, 0, 0, 0, 0x01, 0x00, 0x50, 0x05, 0x52, 0x03, 0xf0, 0x08, 0x06, 0x27, 0x04, 0x3f, 0xef, 0x03, 0x09]) if long \
        else bytes([0x00, 0, 0, 0, 0x11, 0x01, 0x01, 0x00, 0x50, 0x05, 0x52, 0x03, 0xf0, 0x03, 0x09])
    return ft_sf(body + name)

def ft_insert(data):
    return ft_sf(bytes([0xD0, 0x47, 0x04, 0xC0, 0x80, 0x61]) + (len(data) + 5).to_bytes(2, 'big') + data)

def wsf(*sfs):
    return bytes([0xF3]) + b''.join(sfs)

def ft_message(conn, buf, text):
    send_record(conn, wsf(ft_open(b"FT:MSG ")))
    read_record(conn, buf)
    send_record(conn, wsf(ft_sf(bytes([0xD0, 0x47, 0x11, 0x01, 0x05, 0x00, 0x80, 0x00])), ft_insert(text.encode('ascii') + b'$')))
    read_record(conn, buf)

def indfile(conn, buf, cmd):
    """cmd: 'IND$FILE GET|PUT nome [opções]'. Devolve a mensagem para o ecrã."""
    m = re.match(r"(?:TSO\s+)?IND.FILE\s+(GET|PUT)\s+('[^']+'|\S+)(.*)", cmd.strip(), re.I)
    if not m: return "IND$FILE: invalid command"
    op, raw, opts = m.group(1).upper(), m.group(2).upper(), m.group(3).upper()
    # Como o TSO: sem plicas, o nome recebe o prefixo do utilizador
    name = raw.strip("'") if raw.startswith("'") else "EDUARDO." + raw
    ascii_mode, crlf = "ASCII" in opts, "CRLF" in opts
    print(f"  IND$FILE {op} {name} ascii={ascii_mode} crlf={crlf}")
    if op == "GET":
        if name not in DATASETS:
            ft_message(conn, buf, "TRANS34 Host data set not found; file transfer canceled")
            return f"Data set {name} not found"
        send_record(conn, wsf(ft_open(b"FT:DATA"))); read_record(conn, buf)
        data = bytearray()
        for rec in DATASETS[name]:
            data += bytes(FT2ASC[b] for b in rec) if ascii_mode else rec
            if crlf: data += b"\r\n"
        if ascii_mode: data += b"\x1a"
        for i in range(0, len(data), 1000):
            send_record(conn, wsf(ft_sf(bytes([0xD0, 0x47, 0x11, 0x01, 0x05, 0x00, 0x80, 0x00])), ft_insert(bytes(data[i:i + 1000]))))
            ack = read_record(conn, buf)
            if ack[4:6] != b"\x47\x05":
                ft_message(conn, buf, "TRANS13 Error writing file to PC; file transfer canceled"); return "Transfer cancelled by the PC"
        send_record(conn, wsf(ft_sf(bytes([0xD0, 0x41, 0x12])))); read_record(conn, buf)
        ft_message(conn, buf, "TRANS03   File transfer complete")
        return f"{name}: {len(DATASETS[name])} records sent to the PC"
    # PUT
    send_record(conn, wsf(ft_open(b"FT:DATA", long=True))); read_record(conn, buf)
    data = bytearray(); first = True
    while True:
        send_record(conn, wsf(ft_sf(bytes([0xD0, 0x45, 0x11, 0x01, 0x05, 0x00, 0x06, 0x00, 0x09, 0x05, 0x01, 0x03, 0x00])),
                              ft_sf(bytes([0xD0, 0x46, 0x11, 0x01, 0x04, 0x00, 0x80]))))
        r = read_record(conn, buf)
        if first:  # como um host real: Read Modified depois do primeiro bloco
            send_record(conn, bytes([0xF6])); r2 = read_record(conn, buf); assert r2 == r, "RM must repeat the block"; first = False
        if r[4:6] == b"\x46\x08":
            if r[8:10] != b"\x22\x00":
                ft_message(conn, buf, "TRANS13 Error reading file from PC; file transfer canceled"); return "Transfer cancelled by the PC"
            break
        n = int.from_bytes(r[15:17], 'big') - 5
        data += r[17:17 + n]
    send_record(conn, wsf(ft_sf(bytes([0xD0, 0x41, 0x12])))); read_record(conn, buf)
    if ascii_mode:
        text = bytes(data).rstrip(b"\x1a")
        lines = text.split(b"\r\n") if crlf else [text]
        if lines and lines[-1] == b"": lines.pop()
        recs = [bytes(ASC2FT[b] for b in l) for l in lines]
    else:
        recs = [bytes(data)]
    DATASETS[name] = (DATASETS.get(name, []) if "APPEND" in opts else []) + recs
    ft_message(conn, buf, "TRANS03   File transfer complete")
    preview = recs[0].decode('cp037')[:30] if recs else ""
    return f"{name}: {len(recs)} records stored ({len(data)} bytes) {preview}"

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
        command = "".join(bytes(t).decode('cp037') for _, t in fields).strip()
        if aid == 0x7D and re.match(r"IND.FILE\s", command, re.I):
            # Como o ISPF: na linha "Option ===>" os comandos TSO precisam do prefixo "TSO "
            send_record(conn, screen("Invalid option: '" + command.split()[0] + "' (use TSO IND$FILE)"))
            continue
        if aid == 0x7D and re.match(r"TSO\s+IND.FILE\s", command, re.I):
            send_record(conn, screen(indfile(conn, buf, command)))
            continue
        names = {0x7D: "ENTER", 0xF1: "PF1", 0x6C: "PA1", 0x6D: "CLEAR", 0xC1: "PF13"}
        send_record(conn, screen(f"Received {names.get(aid, hex(aid))}: {typed or '(no data)'}"))

srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 3270)); srv.listen()
print("fake host listening", srv.getsockname(), "BIG" if BIG else ""); sys.stdout.flush()
while True:
    c, _ = srv.accept(); print("client connected"); sys.stdout.flush()
    threading.Thread(target=handle, args=(c,), daemon=True).start()
