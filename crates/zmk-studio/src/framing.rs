//! ZMK Studio transport framing.
//!
//! Each protobuf message is wrapped as `SOF payload EOF`, where any payload
//! byte equal to `SOF`, `ESC` or `EOF` is preceded by `ESC`
//! (see `app/src/studio/msg_framing.{c,h}` in ZMK and `framing.ts` in
//! zmk-studio-ts-client). Frames are a byte stream: they may be split over
//! several BLE indications, and an indication may carry several frames.

pub const SOF: u8 = 0xAB;
pub const ESC: u8 = 0xAC;
pub const EOF: u8 = 0xAD;

/// Wrap one message into a frame.
pub fn encode(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 4);
    out.push(SOF);
    for &b in payload {
        if matches!(b, SOF | ESC | EOF) {
            out.push(ESC);
        }
        out.push(b);
    }
    out.push(EOF);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for SOF; other bytes are discarded.
    Idle,
    InFrame,
    Escaped,
}

/// Incremental frame decoder, mirroring the firmware state machine.
#[derive(Debug)]
pub struct Decoder {
    state: State,
    buf: Vec<u8>,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Decoder {
            state: State::Idle,
            buf: Vec::new(),
        }
    }

    /// Feed received bytes, returning every frame payload completed by them.
    pub fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let mut frames = Vec::new();
        for &b in data {
            match self.state {
                State::Idle => {
                    if b == SOF {
                        self.buf.clear();
                        self.state = State::InFrame;
                    } else {
                        log::debug!("studio framing: discarding byte 0x{b:02x} outside frame");
                    }
                }
                State::InFrame => match b {
                    SOF => {
                        // Unescaped SOF mid-frame: drop the partial frame and restart.
                        log::warn!("studio framing: unexpected SOF, dropping partial frame");
                        self.buf.clear();
                    }
                    ESC => self.state = State::Escaped,
                    EOF => {
                        frames.push(std::mem::take(&mut self.buf));
                        self.state = State::Idle;
                    }
                    _ => self.buf.push(b),
                },
                State::Escaped => {
                    self.buf.push(b);
                    self.state = State::InFrame;
                }
            }
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_plain() {
        assert_eq!(encode(&[1, 2, 3]), vec![SOF, 1, 2, 3, EOF]);
        assert_eq!(encode(&[]), vec![SOF, EOF]);
    }

    #[test]
    fn encode_escapes_special_bytes() {
        assert_eq!(
            encode(&[SOF, 0x10, ESC, EOF]),
            vec![SOF, ESC, SOF, 0x10, ESC, ESC, ESC, EOF, EOF]
        );
    }

    #[test]
    fn roundtrip_all_bytes() {
        let payload: Vec<u8> = (0..=255).collect();
        let mut d = Decoder::new();
        assert_eq!(d.push(&encode(&payload)), vec![payload]);
    }

    #[test]
    fn decode_split_across_chunks() {
        let frame = encode(&[0x08, ESC, 0x01, EOF, 0x02]);
        let mut d = Decoder::new();
        let mut got = Vec::new();
        for chunk in frame.chunks(2) {
            got.extend(d.push(chunk));
        }
        assert_eq!(got, vec![vec![0x08, ESC, 0x01, EOF, 0x02]]);
    }

    #[test]
    fn decode_multiple_frames_in_one_chunk_and_garbage() {
        let mut data = vec![0x00, 0x42];
        data.extend(encode(&[1]));
        data.push(0x99);
        data.extend(encode(&[2, 3]));
        let mut d = Decoder::new();
        assert_eq!(d.push(&data), vec![vec![1], vec![2, 3]]);
    }

    #[test]
    fn decode_resyncs_on_unescaped_sof() {
        let mut d = Decoder::new();
        let mut data = vec![SOF, 1, 2];
        data.extend(encode(&[7]));
        assert_eq!(d.push(&data), vec![vec![7]]);
    }
}
