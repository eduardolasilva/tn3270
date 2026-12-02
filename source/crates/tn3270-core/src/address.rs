//! Endereços de buffer 3270 (12 e 14 bits).

const CODE_TABLE: [u8; 64] = [
    0x40, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, //
    0x50, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, //
    0x60, 0x61, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, //
    0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0x7A, 0x7B, 0x7C, 0x7D, 0x7E, 0x7F,
];

/// 14 bits se os dois bits altos do 1.º byte forem 00; caso contrário 12 bits.
pub fn decode(b1: u8, b2: u8) -> usize {
    if b1 & 0xC0 == 0 {
        (((b1 & 0x3F) as usize) << 8) | b2 as usize
    } else {
        (((b1 & 0x3F) as usize) << 6) | (b2 & 0x3F) as usize
    }
}

/// Codifica; usa 14 bits apenas quando o buffer excede 4096 posições.
pub fn encode(address: usize, buffer_size: usize) -> (u8, u8) {
    if buffer_size > 4096 || address > 0x0FFF {
        (((address >> 8) & 0x3F) as u8, (address & 0xFF) as u8)
    } else {
        (CODE_TABLE[(address >> 6) & 0x3F], CODE_TABLE[address & 0x3F])
    }
}

pub fn encode_six_bits(value: u8) -> u8 {
    CODE_TABLE[(value & 0x3F) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_bit_round_trip() {
        for a in 0..1920 {
            let (b1, b2) = encode(a, 1920);
            assert_eq!(decode(b1, b2), a);
        }
        assert_eq!(encode(1919, 1920), (0x5D, 0x7F));
    }

    #[test]
    fn fourteen_bit_for_large_buffers() {
        let (b1, b2) = encode(5000, 8000);
        assert_eq!(b1 & 0xC0, 0);
        assert_eq!(decode(b1, b2), 5000);
    }
}
