//! A USB keyboard the console doesn't hand to titles: its `libSceKeyboard` reports none for some, though they are
//! plugged in. It is read here in the boot protocol every USB keyboard has (HID 1.11, appendix B).

/// What is held on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// Usages 0xE0 to 0xE7, a bit each.
    pub modifiers: u8,
    /// Usages, 0 for none.
    pub held: [u8; 6],
}

impl Keys {
    /// A boot report: modifiers, a reserved byte, six keys.
    #[cfg_attr(not(target_vendor = "ps5"), allow(dead_code))]
    pub(crate) fn read(report: &[u8]) -> Option<Self> {
        let [modifiers, _, held @ ..] = report.first_chunk::<8>()?;
        // All of them 1: more keys are down than it can tell apart.
        (held[0] != 1).then_some(Self {
            modifiers: *modifiers,
            held: *held,
        })
    }
}

/// The boot keyboard among a configuration's interfaces, the endpoint its reports come from, and the size of that
/// endpoint's packets.
#[cfg_attr(not(target_vendor = "ps5"), allow(dead_code))]
pub(crate) fn interface(descriptor: &[u8]) -> Option<(u8, u8, u16)> {
    let mut rest = descriptor;
    let mut keyboard = None;
    while let [length, kind, ..] = *rest {
        if length < 2 {
            break;
        }
        let (one, after) = rest.split_at_checked(usize::from(length))?;
        match (kind, one) {
            (4, [_, _, number, _, _, class, sub, protocol, ..]) => {
                keyboard = ([*class, *sub, *protocol] == [3, 1, 1]).then_some(*number);
            }
            (5, [_, _, endpoint, attributes, low, high, ..])
                if endpoint & 0x80 != 0 && attributes & 3 == 3 =>
            {
                if let Some(number) = keyboard {
                    return Some((number, *endpoint, u16::from_le_bytes([*low, *high])));
                }
            }
            _ => {}
        }
        rest = after;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_is_found_beside_a_mouse() {
        let hid = [9, 0x21, 0x11, 1, 0, 1, 0x22, 65, 0];
        let mouse = [9, 4, 0, 0, 1, 3, 1, 2, 0];
        let keyboard = [9, 4, 1, 0, 1, 3, 1, 1, 0];
        let descriptor = [
            &[9, 2, 59, 0, 2, 1, 0, 0xa0, 50][..],
            &mouse,
            &hid,
            &[7, 5, 0x81, 3, 8, 0, 10],
            &keyboard,
            &hid,
            &[7, 5, 0x82, 3, 8, 0, 10],
        ]
        .concat();
        assert_eq!(interface(&descriptor), Some((1, 0x82, 8)));
        assert_eq!(interface(&descriptor[..34]), None);
        assert_eq!(interface(&[0; 8]), None);
    }

    #[test]
    fn a_report_says_what_is_held() {
        let keys = Keys::read(&[0x02, 0, 0x1d, 0x52, 0, 0, 0, 0]).unwrap();
        assert_eq!((keys.modifiers, keys.held), (2, [0x1d, 0x52, 0, 0, 0, 0]));
        assert_eq!(Keys::read(&[0, 0, 1, 1, 1, 1, 1, 1]), None);
        assert_eq!(Keys::read(&[0, 0, 4]), None);
    }
}
