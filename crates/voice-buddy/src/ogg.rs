//! The clip as Ogg Opus (RFC 7845): 16 kHz mono speech at 24 kbps, about a
//! twelfth of the WAV it replaces, so a long dictation uploads in a fraction
//! of the time. Against VoiceBuddy Cloud's text for 35 real dictations, GPT
//! heard it as well as the WAV. libopus encodes (the same statically linked
//! library VoiceBuddy Cloud's client uses); the Ogg pages are written here.
use opus::{Application, Bandwidth, Bitrate, Channels, Encoder, Signal};

const RATE: u32 = 16_000;
/// 20 ms frames.
const FRAME: usize = 320;
/// Ogg Opus counts granule positions at 48 kHz whatever the input rate.
const GRANULE_PER_SAMPLE: u64 = 48_000 / RATE as u64;
const BITRATE: i32 = 24_000;
/// About a second of packets per page.
const PACKETS_PER_PAGE: usize = 50;
/// Any stream serial number works for a single stream.
const SERIAL: u32 = 0x5642_4459;
const MAX_PACKET: usize = 1_500;

/// Encodes 16 kHz mono samples. Fails only if libopus refuses its settings.
pub fn encode(samples: &[f32]) -> Result<Vec<u8>, opus::Error> {
    let mut encoder = Encoder::new(RATE, Channels::Mono, Application::Voip)?;
    encoder.set_bitrate(Bitrate::Bits(BITRATE))?;
    encoder.set_signal(Signal::Voice)?;
    encoder.set_bandwidth(Bandwidth::Wideband)?;
    encoder.set_complexity(8)?;
    let pre_skip = u16::try_from(encoder.get_lookahead()?.max(0) as u64 * GRANULE_PER_SAMPLE)
        .unwrap_or(u16::MAX);

    let mut stream = Stream::default();
    stream.page(&[&head(pre_skip)], 0, 0x02);
    stream.page(&[&tags()], 0, 0);

    let mut packets: Vec<Vec<u8>> = Vec::with_capacity(PACKETS_PER_PAGE);
    let mut encoded: u64 = 0;
    let frames = samples.len().div_ceil(FRAME).max(1);
    let mut frame = [0.0f32; FRAME];
    for index in 0..frames {
        let start = index * FRAME;
        let chunk = &samples[start.min(samples.len())..(start + FRAME).min(samples.len())];
        frame[..chunk.len()].copy_from_slice(chunk);
        frame[chunk.len()..].fill(0.0);
        packets.push(encoder.encode_vec_float(&frame, MAX_PACKET)?);
        encoded += FRAME as u64;
        let last = index + 1 == frames;
        if packets.len() == PACKETS_PER_PAGE || last {
            // The last page's granule trims the padding of the final frame.
            let granule = if last {
                u64::from(pre_skip) + samples.len() as u64 * GRANULE_PER_SAMPLE
            } else {
                u64::from(pre_skip) + encoded * GRANULE_PER_SAMPLE
            };
            let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
            stream.page(&refs, granule, if last { 0x04 } else { 0 });
            packets.clear();
        }
    }
    Ok(stream.bytes)
}

/// `OpusHead`: version 1, one channel, the pre-skip, the input rate, no gain,
/// channel mapping family 0.
fn head(pre_skip: u16) -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(1);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&RATE.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(0);
    head
}

/// `OpusTags` with a vendor string and no comments.
fn tags() -> Vec<u8> {
    let vendor = b"Hex";
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes());
    tags
}

#[derive(Default)]
struct Stream {
    bytes: Vec<u8>,
    sequence: u32,
}

impl Stream {
    /// One page holding whole packets: each packet laced as 255-byte segments
    /// and a shorter last one (zero when it divides evenly).
    fn page(&mut self, packets: &[&[u8]], granule: u64, flags: u8) {
        let lacing: Vec<u8> = packets
            .iter()
            .flat_map(|packet| {
                let full = packet.len() / 255;
                std::iter::repeat_n(255u8, full).chain([(packet.len() % 255) as u8])
            })
            .collect();
        debug_assert!(lacing.len() <= 255, "a page holds at most 255 segments");
        let start = self.bytes.len();
        self.bytes.extend_from_slice(b"OggS");
        self.bytes.push(0);
        self.bytes.push(flags);
        self.bytes.extend_from_slice(&granule.to_le_bytes());
        self.bytes.extend_from_slice(&SERIAL.to_le_bytes());
        self.bytes.extend_from_slice(&self.sequence.to_le_bytes());
        self.bytes.extend_from_slice(&[0; 4]);
        self.bytes.push(lacing.len() as u8);
        self.bytes.extend_from_slice(&lacing);
        for packet in packets {
            self.bytes.extend_from_slice(packet);
        }
        let crc = crc32(&self.bytes[start..]);
        self.bytes[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
        self.sequence += 1;
    }
}

/// Ogg's CRC-32: polynomial 0x04C11DB7, no reflection, zero start, no final XOR.
fn crc32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |crc, &byte| {
        (0..8).fold(crc ^ (u32::from(byte) << 24), |crc, _| {
            if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Page<'a> {
        flags: u8,
        granule: u64,
        sequence: u32,
        packets: Vec<&'a [u8]>,
    }

    /// Reads the pages back, checking each one's capture pattern and CRC.
    fn pages(bytes: &[u8]) -> Vec<Page<'_>> {
        let mut pages = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            assert_eq!(&bytes[at..at + 4], b"OggS");
            let count = bytes[at + 26] as usize;
            let lacing = &bytes[at + 27..at + 27 + count];
            let body: usize = lacing.iter().map(|&n| n as usize).sum();
            let end = at + 27 + count + body;
            let mut copy = bytes[at..end].to_vec();
            let stored = u32::from_le_bytes(copy[22..26].try_into().unwrap());
            copy[22..26].fill(0);
            assert_eq!(crc32(&copy), stored, "page CRC");
            let mut packets = Vec::new();
            let mut offset = at + 27 + count;
            let mut length = 0;
            for &segment in lacing {
                length += segment as usize;
                if segment < 255 {
                    packets.push(&bytes[offset..offset + length]);
                    offset += length;
                    length = 0;
                }
            }
            pages.push(Page {
                flags: bytes[at + 5],
                granule: u64::from_le_bytes(bytes[at + 6..at + 14].try_into().unwrap()),
                sequence: u32::from_le_bytes(bytes[at + 18..at + 22].try_into().unwrap()),
                packets,
            });
            at = end;
        }
        pages
    }

    fn tone(seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|n| (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.3)
            .collect()
    }

    #[test]
    fn the_stream_is_well_formed_ogg_opus() {
        let samples = tone(2.31);
        let ogg = encode(&samples).unwrap();
        let pages = pages(&ogg);
        assert_eq!(pages[0].flags, 0x02, "beginning of stream");
        assert!(pages[0].packets[0].starts_with(b"OpusHead"));
        assert!(pages[1].packets[0].starts_with(b"OpusTags"));
        assert_eq!(pages.last().unwrap().flags, 0x04, "end of stream");
        assert!(
            pages
                .iter()
                .enumerate()
                .all(|(n, page)| page.sequence == n as u32)
        );
        let head = pages[0].packets[0];
        let pre_skip = u64::from(u16::from_le_bytes([head[10], head[11]]));
        assert_eq!(u32::from_le_bytes(head[12..16].try_into().unwrap()), RATE);
        // The final granule trims the last frame's padding exactly.
        assert_eq!(
            pages.last().unwrap().granule,
            pre_skip + samples.len() as u64 * GRANULE_PER_SAMPLE
        );
        let audio: Vec<&[u8]> = pages[2..]
            .iter()
            .flat_map(|page| page.packets.clone())
            .collect();
        assert_eq!(audio.len(), samples.len().div_ceil(FRAME));
    }

    #[test]
    fn speech_rate_audio_is_a_fraction_of_its_wav_and_decodes_back() {
        let samples = tone(10.0);
        let ogg = encode(&samples).unwrap();
        let wav_bytes = samples.len() * 2;
        assert!(ogg.len() < wav_bytes / 6, "{} vs {wav_bytes}", ogg.len());
        let mut decoder = opus::Decoder::new(RATE, Channels::Mono).unwrap();
        let mut decoded = Vec::new();
        for page in &pages(&ogg)[2..] {
            for packet in &page.packets {
                let mut out = [0.0f32; FRAME];
                let n = decoder.decode_float(packet, &mut out, false).unwrap();
                decoded.extend_from_slice(&out[..n]);
            }
        }
        let energy = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32;
        let (original, round_trip) = (energy(&samples), energy(&decoded[FRAME..]));
        assert!(
            (round_trip / original - 1.0).abs() < 0.2,
            "{round_trip} vs {original}"
        );
    }

    #[test]
    fn long_packets_are_laced_across_segments() {
        let mut stream = Stream::default();
        let big = vec![7u8; 600];
        stream.page(&[&big, &[1, 2, 3]], 9, 0);
        let page = &pages(&stream.bytes)[0];
        assert_eq!(page.packets, [&big[..], &[1, 2, 3][..]]);
        assert_eq!(page.granule, 9);
    }

    #[test]
    fn crc_matches_the_ogg_reference_value() {
        // CRC-32/MPEG-2-style parameters without the initial inversion:
        // "123456789" checks to 0x89A1897F.
        assert_eq!(crc32(b"123456789"), 0x89A1_897F);
    }
}
