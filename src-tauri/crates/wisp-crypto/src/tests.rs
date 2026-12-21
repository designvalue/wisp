use super::*;
use std::io::Cursor;

fn key(b: u8) -> Key {
    Key::from_bytes([b; 32])
}

fn pcm(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

fn sealed(data: &[u8], flush_every: Option<usize>, chunk: usize) -> Vec<u8> {
    let mut w = SealedWriter::with_chunk_size(Vec::new(), &key(1), AudioFormat::mono16(16_000), chunk).unwrap();
    match flush_every {
        Some(step) => {
            for part in data.chunks(step) {
                w.write_all(part).unwrap();
                w.flush().unwrap();
            }
        }
        None => w.write_all(data).unwrap(),
    }
    w.finish().unwrap()
}

fn read_all<R: Read>(mut r: R) -> Vec<u8> {
    let mut out = Vec::new();
    r.read_to_end(&mut out).unwrap();
    out
}

#[test]
fn round_trip_with_flushes_and_seeks() {
    let data = pcm(10_000);
    for (flush, chunk) in [(None, 1000), (Some(333), 1000), (Some(1), 64), (Some(5000), 4096)] {
        let file = sealed(&data, flush, chunk);
        assert!(!file.windows(16).any(|w| w == &data[100..116]), "plaintext leaked");
        let mut r = SealedReader::new(Cursor::new(file), &key(1)).unwrap();
        assert_eq!(r.len(), data.len() as u64);
        assert_eq!(r.format(), AudioFormat::mono16(16_000));
        assert_eq!(read_all(&mut r), data);
        for at in [0u64, 1, 999, 1000, 4097, 9_999] {
            r.seek(SeekFrom::Start(at)).unwrap();
            let mut b = [0u8; 50];
            let n = r.read(&mut b).unwrap();
            assert!(n > 0);
            assert_eq!(&b[..n], &data[at as usize..at as usize + n]);
        }
        r.seek(SeekFrom::End(-3)).unwrap();
        assert_eq!(read_all(&mut r), &data[data.len() - 3..]);
    }
}

#[test]
fn wrong_key_and_tampering_are_refused() {
    let file = sealed(&pcm(5000), Some(700), 1000);
    assert!(SealedReader::new(Cursor::new(file.clone()), &key(2)).is_err());

    // A flipped ciphertext byte in a later chunk fails when read.
    let mut bad = file.clone();
    let at = bad.len() - 40;
    bad[at] ^= 1;
    let r = SealedReader::new(Cursor::new(bad), &key(1)).unwrap();
    let mut out = Vec::new();
    assert!(r.take(u64::MAX).read_to_end(&mut out).is_err());

    // The header (sample rate) is authenticated too.
    let mut bad = file.clone();
    bad[12] ^= 1;
    assert!(SealedReader::new(Cursor::new(bad), &key(1)).is_err());

    // Swapping two chunks of the same size is detected (nonce = index).
    let file = sealed(&pcm(3000), None, 1000);
    let c = 4 + 1000 + 16;
    let mut swapped = file.clone();
    swapped[64..64 + c].copy_from_slice(&file[64 + c..64 + 2 * c]);
    swapped[64 + c..64 + 2 * c].copy_from_slice(&file[64..64 + c]);
    assert!(SealedReader::new(Cursor::new(swapped), &key(1)).is_err());
}

#[test]
fn a_torn_last_chunk_ends_the_file() {
    let data = pcm(2500);
    let file = sealed(&data, None, 1000);
    let mut torn = file.clone();
    torn.truncate(file.len() - 10);
    let r = SealedReader::new(Cursor::new(torn), &key(1)).unwrap();
    assert_eq!(read_all(r), &data[..2000]);
    // Only a header: empty, not an error.
    let r = SealedReader::new(Cursor::new(file[..64].to_vec()), &key(1)).unwrap();
    assert!(r.is_empty());
}

#[test]
fn hound_reads_sealed_audio_as_wav() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("m-microphone.wav");
    let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&plain, spec).unwrap();
    let samples: Vec<i16> = (0..100_000).map(|i| ((i * 37) % 20_000) as i16 - 10_000).collect();
    for s in &samples {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();

    let dst = sealed_path(&plain);
    assert!(dst.to_string_lossy().ends_with("m-microphone.wav.enc"));
    let k = key(9);
    assert_eq!(seal_wav_file(&plain, &dst, &k).unwrap(), 200_000);
    assert!(is_sealed(&dst).unwrap() && !is_sealed(&plain).unwrap());
    assert!(!dst.with_extension("enc.part").exists());

    let mut r = hound::WavReader::new(open_audio_with(&dst, Some(&k)).unwrap()).unwrap();
    assert_eq!(r.spec(), spec);
    assert_eq!(r.duration(), 100_000);
    r.seek(50_000).unwrap();
    let got: Vec<i16> = r.samples::<i16>().map(|s| s.unwrap()).collect();
    assert_eq!(got, &samples[50_000..]);
    assert_eq!(open_audio_with(&dst, Some(&k)).unwrap().wav_len().unwrap(), 44 + 200_000);

    // Plain files still open; sealed ones need the key.
    assert_eq!(hound::WavReader::new(open_audio_with(&plain, None).unwrap()).unwrap().duration(), 100_000);
    assert!(open_audio_with(&dst, None).is_err());
    assert!(open_audio_with(&dst, Some(&key(8))).is_err());
}

#[test]
fn keys_round_trip_and_derive_distinct_keys() {
    let k = Key::generate().unwrap();
    assert_eq!(Key::from_hex(&k.to_hex()).unwrap(), k);
    assert!(Key::from_hex("zz").is_none());
    assert_ne!(k.derive("a"), k.derive("b"));
    assert_ne!(k.derive_with_salt(b"1", "a"), k.derive_with_salt(b"2", "a"));
    assert_eq!(format!("{k:?}"), "Key(…)");
    assert!(install(k.clone()));
    assert!(install(k.clone()));
    assert!(!install(key(3)));
    assert_eq!(installed(), Some(&k));
}

#[test]
fn password_locked_key_round_trip() {
    let k = Key::generate().unwrap();
    let locked = lock_with_password(&k, "correct horse").unwrap();
    assert!(locked.starts_with("wisp-key-v1$") && !locked.contains(&k.to_hex()));
    assert_eq!(unlock_with_password(&locked, "correct horse").unwrap(), k);
    assert_eq!(unlock_with_password(&locked, "wrong horse").unwrap_err(), PasswordError::WrongPassword);
    assert_eq!(unlock_with_password("nonsense", "x").unwrap_err(), PasswordError::Damaged);
    // Settings from a file can't ask for huge memory.
    let parts: Vec<&str> = locked.split('$').collect();
    let greedy = [parts[0], "99999999", parts[2], parts[3], parts[4], parts[5], parts[6]].join("$");
    assert_eq!(unlock_with_password(&greedy, "correct horse").unwrap_err(), PasswordError::Damaged);
}

#[test]
fn reseal_moves_a_recording_to_another_key() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Key::generate().unwrap(), Key::generate().unwrap());
    let src = dir.path().join("a.wav.enc");
    let mut w = SealedWriter::create(&src, &a, AudioFormat::mono16(16_000)).unwrap();
    let samples: Vec<i16> = (0..100_000).map(|i| (i % 300) as i16).collect();
    w.write_i16(&samples).unwrap();
    w.finish().unwrap();
    let dst = dir.path().join("b.wav.enc");
    assert_eq!(reseal(&src, &a, &dst, &b).unwrap(), 200_000);
    assert!(SealedReader::open(&dst, &a).is_err());
    let mut r = SealedReader::open(&dst, &b).unwrap();
    let mut plain = Vec::new();
    r.read_to_end(&mut plain).unwrap();
    let back: Vec<i16> = plain.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    assert_eq!(back, samples);
    assert_eq!(r.format(), AudioFormat::mono16(16_000));
}
