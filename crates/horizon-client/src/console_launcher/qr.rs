//! A QR code (ISO/IEC 18004) of a short address, for a phone's camera: always version 3 with error correction
//! level L and mask 0, which is room for 53 bytes.

pub const SIZE: usize = 29;
const DATA: usize = 55;
const CORRECTION: usize = 15;
/// Level L and mask 0, with their own error correction.
const FORMAT: u32 = 0x77c4;

/// The dark modules, by row.
pub type Modules = [[bool; SIZE]; SIZE];

/// None when `text` is too long for it.
pub fn encode(text: &str) -> Option<Modules> {
    let bytes = text.as_bytes();
    if bytes.len() > DATA - 2 {
        return None;
    }
    // Byte mode (0100), the length and the bytes, so everything is half a byte along.
    let mut words = vec![0x40 | (bytes.len() >> 4) as u8, (bytes.len() << 4) as u8];
    for byte in bytes {
        *words.last_mut()? |= byte >> 4;
        words.push(byte << 4);
    }
    words.extend([0xec, 0x11].iter().cycle().take(DATA - words.len()));
    words.extend(correction(&words));

    let mut modules = [[false; SIZE]; SIZE];
    let mut fixed = [[false; SIZE]; SIZE];
    let mut set = |x: usize, y: usize, dark: bool| {
        modules[y][x] = dark;
        fixed[y][x] = true;
    };
    for i in 0..SIZE {
        set(6, i, i % 2 == 0);
        set(i, 6, i % 2 == 0);
    }
    // The three corner squares with their clear edge, then the small one.
    for (left, top) in [(0, 0), (SIZE - 7, 0), (0, SIZE - 7)] {
        for y in top.max(1) - 1..(top + 8).min(SIZE) {
            for x in left.max(1) - 1..(left + 8).min(SIZE) {
                let ring = x.abs_diff(left + 3).max(y.abs_diff(top + 3));
                set(x, y, ring != 2 && ring != 4);
            }
        }
    }
    for y in 20..25_usize {
        for x in 20..25_usize {
            set(x, y, x.abs_diff(22).max(y.abs_diff(22)) != 1);
        }
    }
    for i in 0..15 {
        let dark = FORMAT >> i & 1 == 1;
        let (x, y) = match i {
            0..=5 => (8, i),
            6 | 7 => (8, i + 1),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
        set(x, y, dark);
        let (x, y) = if i < 8 {
            (SIZE - 1 - i, 8)
        } else {
            (8, SIZE - 15 + i)
        };
        set(x, y, dark);
    }
    set(8, SIZE - 8, true);

    // Up and down in columns of two from the right, around what is fixed.
    let mut bits =
        (words.iter()).flat_map(|word| (0..8).rev().map(move |bit| word >> bit & 1 == 1));
    let columns = (0..SIZE / 2).map(|i| SIZE - 1 - 2 * i);
    for (i, right) in columns.enumerate() {
        // The column of the timing pattern is left out.
        let right = if right <= 6 { right - 1 } else { right };
        for step in 0..SIZE {
            let y = if i % 2 == 0 { SIZE - 1 - step } else { step };
            for x in [right, right - 1] {
                if !fixed[y][x] {
                    modules[y][x] = bits.next().unwrap_or(false) != ((x + y) % 2 == 0);
                }
            }
        }
    }
    Some(modules)
}

/// The Reed-Solomon remainder, over the field of 256 the code uses.
fn correction(data: &[u8]) -> [u8; CORRECTION] {
    let times = |mut a: u8, mut b: u8| {
        let mut product = 0;
        while b != 0 {
            if b & 1 == 1 {
                product ^= a;
            }
            a = (a << 1) ^ if a & 0x80 == 0 { 0 } else { 0x1d };
            b >>= 1;
        }
        product
    };
    // (x - 1)(x - 2)(x - 4)…, without its leading 1.
    let mut divisor = [0; CORRECTION];
    divisor[CORRECTION - 1] = 1;
    let mut root = 1;
    for _ in 0..CORRECTION {
        for i in 0..CORRECTION {
            divisor[i] = times(divisor[i], root) ^ divisor.get(i + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut remainder = [0; CORRECTION];
    for byte in data {
        let factor = byte ^ remainder[0];
        remainder.rotate_left(1);
        remainder[CORRECTION - 1] = 0;
        for (r, d) in remainder.iter_mut().zip(divisor) {
            *r ^= times(d, factor);
        }
    }
    remainder
}
