//! Scaffolding room codes.
//!
//! The format and checksum are defined by the public Scaffolding protocol and
//! match the implementation used by PCL-CE (Apache-2.0).

const CHARS: &[u8; 34] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CODE_LEN: usize = 21;
const PAYLOAD_LEN: usize = 19;
const DATA_LEN: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub code: String,
    pub network_name: String,
    pub network_secret: String,
}

impl Room {
    pub fn create() -> Self {
        let value = uuid::Uuid::new_v4().as_u128() % 34u128.pow(DATA_LEN as u32);
        let value = value - value % 7;
        Self::from_value(value)
    }

    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim().to_ascii_uppercase();
        if input.len() < CODE_LEN {
            return None;
        }
        for window in input.as_bytes().windows(CODE_LEN) {
            if window[0] != b'U' || window[1] != b'/' {
                continue;
            }
            let payload = &window[2..];
            if payload[4] != b'-' || payload[9] != b'-' || payload[14] != b'-' {
                continue;
            }
            let mut values = [0u8; DATA_LEN];
            let mut index = 0;
            let mut valid = true;
            for (offset, byte) in payload.iter().enumerate() {
                if offset == 4 || offset == 9 || offset == 14 {
                    continue;
                }
                let Some(value) = lookup(*byte) else {
                    valid = false;
                    break;
                };
                values[index] = value;
                index += 1;
            }
            if !valid || index != DATA_LEN {
                continue;
            }
            let mut value = 0u128;
            for i in 0..DATA_LEN {
                value = value * 34 + values[DATA_LEN - 1 - i] as u128;
            }
            if value % 7 != 0 {
                continue;
            }
            return Some(Self::from_value(value));
        }
        None
    }

    fn from_value(value: u128) -> Self {
        let mut chars = [0u8; DATA_LEN];
        let mut value_left = value;
        for char in chars.iter_mut() {
            *char = CHARS[(value_left % 34) as usize];
            value_left /= 34;
        }
        assert_eq!(value_left, 0);

        let mut payload = String::with_capacity(PAYLOAD_LEN);
        for (i, char) in chars.iter().enumerate() {
            if i == 4 || i == 8 || i == 12 {
                payload.push('-');
            }
            payload.push(*char as char);
        }
        Self {
            code: format!("U/{payload}"),
            network_name: format!("scaffolding-mc-{}", &payload[..9]),
            network_secret: payload[10..].to_owned(),
        }
    }
}

fn lookup(byte: u8) -> Option<u8> {
    let byte = match byte {
        b'I' => b'1',
        b'O' => b'0',
        other => other,
    };
    CHARS.iter().position(|c| *c == byte).map(|i| i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_round_trip() {
        for _ in 0..64 {
            let room = Room::create();
            assert_eq!(room.code.len(), CODE_LEN);
            assert_eq!(room.network_name.len(), "scaffolding-mc-XXXX-XXXX".len());
            assert_eq!(room.network_secret.len(), "XXXX-XXXX".len());
            assert_eq!(Room::parse(&room.code), Some(room));
        }
    }

    #[test]
    fn parses_known_code() {
        let room = Room::parse("U/YNZE-U61D-2206-HXRG").expect("valid room");
        assert_eq!(room.network_name, "scaffolding-mc-YNZE-U61D");
        assert_eq!(room.network_secret, "2206-HXRG");
    }

    #[test]
    fn rejects_bad_checksum() {
        assert!(Room::parse("U/0000-0000-0000-0001").is_none());
    }
}
