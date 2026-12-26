//! What an Xbox controller and a title say to each other over USB: GIP for the Xbox One and Series ones,
//! the older reports for the Xbox 360's.
use super::{Reading, button};

pub const MICROSOFT: u16 = 0x045e;
/// PDP and PowerA: their controllers wait for one more message.
const ASKING: [u16; 2] = [0x0e6f, 0x20d6];

/// Which device it is: its maker and product.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Device {
    vendor: u16,
    product: u16,
}

impl Device {
    pub fn of(descriptor: &[u8; 18]) -> Self {
        Self {
            vendor: word(descriptor, 8),
            product: word(descriptor, 10),
        }
    }
}

impl std::fmt::Display for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04x}:{:04x}", self.vendor, self.product)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Gip,
    X360,
}

/// The interface that has the controls, and its two interrupt endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interface {
    pub protocol: Protocol,
    pub number: u8,
    pub input: u8,
    pub output: u8,
}

/// Whether a device can be a controller, by its device descriptor alone. The rest must not be opened: that takes a
/// keyboard or a mouse from the console, which then reads nothing of it.
pub fn may_be_xbox(descriptor: &[u8; 18]) -> bool {
    const MAKERS_OWN: u8 = 0xff;
    descriptor[4] == MAKERS_OWN
}

/// Each interface's class, subclass and protocol, to name a device that has no controls.
pub fn interfaces(descriptor: &[u8]) -> Vec<[u8; 3]> {
    let mut all = Vec::new();
    let mut rest = descriptor;
    while let [length, kind, ..] = *rest {
        let Some((one, after)) = rest.split_at_checked(usize::from(length)) else {
            break;
        };
        if length < 2 {
            break;
        }
        if let (4, [_, _, _, _, _, class, sub, protocol, ..]) = (kind, one) {
            all.push([*class, *sub, *protocol]);
        }
        rest = after;
    }
    all
}

/// Finds the controls in a configuration descriptor.
pub fn interface(descriptor: &[u8]) -> Option<Interface> {
    const INTERFACE: u8 = 4;
    const ENDPOINT: u8 = 5;
    let mut rest = descriptor;
    let mut found: Option<(Protocol, u8)> = None;
    let (mut input, mut output) = (None, None);
    while let [length, kind, ..] = *rest {
        let Some((one, after)) = rest.split_at_checked(usize::from(length)) else {
            break;
        };
        if length < 2 {
            break;
        }
        match (kind, one) {
            (INTERFACE, [_, _, number, _, _, class, sub, protocol, ..]) => {
                if input.is_some() && output.is_some() {
                    break;
                }
                (input, output) = (None, None);
                found = match (class, sub, protocol) {
                    (0xff, 0x47, 0xd0) => Some((Protocol::Gip, *number)),
                    (0xff, 0x5d, 0x01) => Some((Protocol::X360, *number)),
                    _ => None,
                };
            }
            // Interrupt endpoints.
            (ENDPOINT, [_, _, address, attributes, ..])
                if found.is_some() && attributes & 3 == 3 =>
            {
                let end = if address & 0x80 != 0 {
                    &mut input
                } else {
                    &mut output
                };
                end.get_or_insert(*address);
            }
            _ => {}
        }
        rest = after;
    }
    let (protocol, number) = found?;
    Some(Interface {
        protocol,
        number,
        input: input?,
        output: output?,
    })
}

/// What a controller says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Controls(Reading),
    /// The Xbox button, which it repeats until this answer is sent.
    Answer([u8; 13]),
    Nothing,
}

fn word(report: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([report[at], report[at + 1]])
}

fn sticks(report: &[u8], at: usize) -> [[f32; 2]; 2] {
    let axis = |i: usize| (f32::from(word(report, at + 2 * i).cast_signed()) / 32767.0).max(-1.0);
    [[axis(0), axis(1)], [axis(2), axis(3)]]
}

fn buttons(word: u16, table: &[(u16, u32)]) -> u32 {
    table
        .iter()
        .filter(|(bit, _)| word & bit != 0)
        .fold(0, |all, (_, button)| all | button)
}

impl Protocol {
    /// What starts the reports, in order.
    pub fn start(self, device: Device) -> Vec<&'static [u8]> {
        let mut all: Vec<&'static [u8]> = match self {
            // Power on, the newer pads' own start, and the light.
            Self::Gip => vec![
                &[0x05, 0x20, 0x00, 0x01, 0x00],
                &[0x05, 0x20, 0x00, 0x0f, 0x06],
                &[0x0a, 0x20, 0x00, 0x03, 0x00, 0x01, 0x14],
            ],
            // Player one's light.
            Self::X360 => vec![&[0x01, 0x03, 0x06]],
        };
        if self == Self::Gip && ASKING.contains(&device.vendor) {
            all.push(&[0x06, 0x20, 0x00, 0x02, 0x01, 0x00]);
        }
        all
    }

    /// The low and the high motor's strength, until the next one.
    pub fn vibrate(self, [strong, weak]: [u8; 2]) -> Vec<u8> {
        let percent = |level: u8| (u16::from(level) * 100 / 255) as u8;
        match self {
            Self::Gip => vec![
                0x09,
                0x00,
                0x00,
                0x09,
                0x00,
                0x0f,
                0x00,
                0x00,
                percent(strong),
                percent(weak),
                0xff,
                0x00,
                0xff,
            ],
            Self::X360 => vec![0x00, 0x08, 0x00, strong, weak, 0x00, 0x00, 0x00],
        }
    }

    /// Whether the third byte of a message counts the messages.
    pub fn counts(self) -> bool {
        self == Self::Gip
    }

    pub fn read(self, report: &[u8]) -> Said {
        match (self, report) {
            (Self::Gip, [0x20, ..]) if report.len() >= 18 => {
                const BUTTONS: [(u16, u32); 14] = [
                    (0x0004, button::OPTIONS),
                    (0x0008, button::TOUCH_PAD),
                    (0x0010, button::CROSS),
                    (0x0020, button::CIRCLE),
                    (0x0040, button::SQUARE),
                    (0x0080, button::TRIANGLE),
                    (0x0100, button::UP),
                    (0x0200, button::DOWN),
                    (0x0400, button::LEFT),
                    (0x0800, button::RIGHT),
                    (0x1000, button::L1),
                    (0x2000, button::R1),
                    (0x4000, button::L3),
                    (0x8000, button::R3),
                ];
                let [left, right] = sticks(report, 10);
                let pull = |at| (f32::from(word(report, at)) / 1023.0).min(1.0);
                Said::Controls(Reading {
                    buttons: buttons(word(report, 4), &BUTTONS),
                    left,
                    right,
                    triggers: [pull(6), pull(8)],
                })
            }
            (Self::Gip, [0x07, flags, count, ..]) if flags & 0x10 != 0 => Said::Answer([
                0x01, 0x20, *count, 0x09, 0x00, 0x07, 0x20, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
            ]),
            (Self::X360, [0x00, 0x14, ..]) if report.len() >= 14 => {
                const BUTTONS: [(u16, u32); 14] = [
                    (0x0001, button::UP),
                    (0x0002, button::DOWN),
                    (0x0004, button::LEFT),
                    (0x0008, button::RIGHT),
                    (0x0010, button::OPTIONS),
                    (0x0020, button::TOUCH_PAD),
                    (0x0040, button::L3),
                    (0x0080, button::R3),
                    (0x0100, button::L1),
                    (0x0200, button::R1),
                    (0x1000, button::CROSS),
                    (0x2000, button::CIRCLE),
                    (0x4000, button::SQUARE),
                    (0x8000, button::TRIANGLE),
                ];
                let [left, right] = sticks(report, 6);
                Said::Controls(Reading {
                    buttons: buttons(word(report, 2), &BUTTONS),
                    left,
                    right,
                    triggers: [report[4], report[5]].map(|pull| f32::from(pull) / 255.0),
                })
            }
            _ => Said::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Series pad's descriptor: the controls (endpoints 0x82 and 0x02), then sound on isochronous ones.
    #[test]
    fn the_controls_are_found_among_the_interfaces() {
        let gip = [
            9, 2, 64, 0, 2, 1, 0, 0xa0, 250, // configuration
            9, 4, 0, 0, 2, 0xff, 0x47, 0xd0, 0, // interface 0
            7, 5, 0x02, 3, 64, 0, 4, 7, 5, 0x82, 3, 64, 0, 4, // its endpoints
            9, 4, 1, 1, 2, 0xff, 0x47, 0xd0, 0, // interface 1
            7, 5, 0x03, 1, 228, 0, 1, 7, 5, 0x83, 1, 64, 0, 1,
        ];
        let controls = Interface {
            protocol: Protocol::Gip,
            number: 0,
            input: 0x82,
            output: 0x02,
        };
        assert_eq!(interface(&gip), Some(controls));
        assert_eq!(interfaces(&gip), [[0xff, 0x47, 0xd0]; 2]);
        // A keyboard has none, and a descriptor cut short or broken ends quietly.
        assert_eq!(
            interface(&[9, 4, 0, 0, 1, 3, 1, 1, 0, 7, 5, 0x81, 3, 8, 0, 10]),
            None
        );
        assert_eq!(interface(&gip[..20]), None);
        assert_eq!(interface(&[0; 8]), None);
    }

    #[test]
    fn a_keyboard_is_left_to_the_console() {
        let device = |class, sub, protocol, vendor: [u8; 2], product: [u8; 2]| {
            let [v, w] = vendor;
            let [p, q] = product;
            [
                18, 1, 0, 2, class, sub, protocol, 64, v, w, p, q, 0, 1, 1, 2, 0, 1,
            ]
        };
        assert!(may_be_xbox(&device(
            0xff,
            0x47,
            0xd0,
            [0xd6, 0x20],
            [0x01, 0x20]
        )));
        // A keyboard, and a hub.
        assert!(!may_be_xbox(&device(0, 0, 0, [0x2c, 0x1a], [0x80, 0x7c])));
        assert!(!may_be_xbox(&device(9, 0, 1, [0x05, 0xe3], [0x08, 0x06])));
    }

    #[test]
    fn a_series_pads_report_is_read() {
        // A and right bumper, left trigger half way, left stick up, right stick full left.
        let report = [
            0x20, 0x00, 0x05, 0x0e, 0x10, 0x20, 0x00, 0x02, 0x00, 0x00, 0, 0, 0xff, 0x7f, 0x00,
            0x80, 0, 0,
        ];
        let Said::Controls(read) = Protocol::Gip.read(&report) else {
            panic!("not the controls");
        };
        assert_eq!(read.buttons, button::CROSS | button::R1);
        assert_eq!((read.left, read.right), ([0.0, 1.0], [-1.0, 0.0]));
        assert!((read.triggers[0] - 0.5).abs() < 0.01 && read.triggers[1] == 0.0);
        assert_eq!(Protocol::Gip.read(&report[..12]), Said::Nothing);
    }

    #[test]
    fn a_360_pads_report_is_read() {
        let report = [
            0x00, 0x14, 0x11, 0x80, 0xff, 0x00, 0xff, 0x7f, 0, 0, 0, 0, 0x00, 0x80, 0, 0, 0, 0, 0,
            0,
        ];
        let Said::Controls(read) = Protocol::X360.read(&report) else {
            panic!("not the controls");
        };
        assert_eq!(
            read.buttons,
            button::UP | button::OPTIONS | button::TRIANGLE
        );
        assert_eq!((read.left, read.right), ([1.0, 0.0], [0.0, -1.0]));
        assert_eq!(read.triggers, [1.0, 0.0]);
    }
}
