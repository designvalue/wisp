//! Encryption at rest (PRD §12: "Encrypt sensitive local data; store keys in
//! OS vault").
//!
//! - [`Key`]: a 256-bit key. The app keeps one master key in the system
//!   keychain and derives a key per purpose (database, each audio file) with
//!   HKDF-SHA256, so no key is used for two things.
//! - Sealed audio ([`SealedWriter`], [`SealedReader`]): a recording is a
//!   64-byte plaintext header followed by ChaCha20-Poly1305 chunks of PCM.
//!   Each chunk is `u32 plaintext length | ciphertext | 16-byte tag`, its
//!   nonce is its index, and the header is authenticated with every chunk,
//!   so chunks can't be edited, reordered or moved to another file.
//!   A writer seals whatever it has on every `flush`, so a crash loses at most
//!   the audio since the last flush, and a reader stops cleanly at a chunk
//!   that was only partly written. Removing whole chunks from the end can't
//!   be detected (that is what a crash looks like); everything else can.
//! - [`open_wav`] reads either a sealed file or a plain WAV as a
//!   `hound::WavReader`, so the rest of Wisp reads audio one way.
//!
//! Files are only ever created, never appended to after closing, so a
//! chunk index is never used twice with the same file key.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// A 256-bit secret. Zeroed when dropped; never printed.
#[derive(Clone)]
pub struct Key([u8; 32]);

impl Key {
    /// A new random key from the operating system's generator.
    pub fn generate() -> io::Result<Key> {
        let mut k = [0u8; 32];
        getrandom::fill(&mut k).map_err(|e| io::Error::other(format!("no secure random numbers: {e}")))?;
        Ok(Key(k))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Key {
        Key(bytes)
    }

    pub fn from_hex(s: &str) -> Option<Key> {
        let s = s.trim();
        if s.len() != 64 || !s.is_ascii() {
            return None;
        }
        let mut k = [0u8; 32];
        for (i, b) in k.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Key(k))
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// A key for one purpose, e.g. `"wisp database v1"`.
    pub fn derive(&self, purpose: &str) -> Key {
        self.derive_with_salt(&[], purpose)
    }

    /// A key for one purpose and one object (`salt`, e.g. a file id).
    pub fn derive_with_salt(&self, salt: &[u8], purpose: &str) -> Key {
        let hk = hkdf::Hkdf::<Sha256>::new(Some(salt), &self.0);
        let mut out = [0u8; 32];
        hk.expand(purpose.as_bytes(), &mut out).expect("32 bytes is a valid HKDF length");
        Key(out)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        // Not secret-dependent timing in any way that matters here (keys
        // are compared only at start-up), but keep it constant anyway.
        self.0.iter().zip(other.0.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
    }
}

static INSTALLED: OnceLock<Key> = OnceLock::new();

/// Makes `key` this process's master key for sealed audio. Returns `false`
/// if a different key was already installed (it is kept).
pub fn install(key: Key) -> bool {
    let k = INSTALLED.get_or_init(|| key.clone());
    *k == key
}

/// The master key installed with [`install`], if any.
pub fn installed() -> Option<&'static Key> {
    INSTALLED.get()
}

// ---------------------------------------------------------------------------
// Sealed audio format
// ---------------------------------------------------------------------------

const MAGIC: &[u8; 8] = b"WISPSEAL";
const VERSION: u16 = 1;
const KIND_PCM: u16 = 1;
const HEADER_LEN: usize = 64;
const TAG_LEN: usize = 16;
const LEN_PREFIX: usize = 4;
/// Plaintext bytes per full chunk (about 0.7 s of 48 kHz mono 16-bit).
pub const CHUNK_SIZE: usize = 64 * 1024;
const MAX_CHUNK: u32 = 16 * 1024 * 1024;
const AUDIO_PURPOSE: &str = "wisp sealed audio v1";

/// The extension of a sealed recording.
pub const SEALED_EXTENSION: &str = "wav.enc";

/// PCM layout of a sealed recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
}

impl AudioFormat {
    pub fn mono16(sample_rate: u32) -> Self {
        Self { sample_rate, channels: 1, bits_per_sample: 16 }
    }
    fn block_align(&self) -> u64 {
        (self.channels.max(1) as u64) * (self.bits_per_sample as u64 / 8).max(1)
    }
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

const DAMAGED: &str = "the audio file is damaged, or it was encrypted with a different key";

struct Header {
    format: AudioFormat,
    chunk_size: u32,
    raw: [u8; HEADER_LEN],
    file_id: [u8; 16],
}

impl Header {
    fn new(format: AudioFormat, chunk_size: u32) -> io::Result<Self> {
        let mut file_id = [0u8; 16];
        getrandom::fill(&mut file_id).map_err(|e| io::Error::other(format!("no secure random numbers: {e}")))?;
        let mut raw = [0u8; HEADER_LEN];
        raw[0..8].copy_from_slice(MAGIC);
        raw[8..10].copy_from_slice(&VERSION.to_le_bytes());
        raw[10..12].copy_from_slice(&KIND_PCM.to_le_bytes());
        raw[12..16].copy_from_slice(&format.sample_rate.to_le_bytes());
        raw[16..18].copy_from_slice(&format.channels.to_le_bytes());
        raw[18..20].copy_from_slice(&format.bits_per_sample.to_le_bytes());
        raw[20..24].copy_from_slice(&chunk_size.to_le_bytes());
        raw[24..40].copy_from_slice(&file_id);
        Ok(Self { format, chunk_size, raw, file_id })
    }

    fn parse(raw: [u8; HEADER_LEN]) -> io::Result<Self> {
        if &raw[0..8] != MAGIC {
            return Err(invalid("not a sealed Wisp recording"));
        }
        let u16_at = |i: usize| u16::from_le_bytes([raw[i], raw[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]);
        if u16_at(8) != VERSION || u16_at(10) != KIND_PCM {
            return Err(invalid("this recording was made by a newer version of Wisp"));
        }
        let format = AudioFormat { sample_rate: u32_at(12), channels: u16_at(16), bits_per_sample: u16_at(18) };
        let chunk_size = u32_at(20);
        if format.sample_rate == 0
            || format.channels == 0
            || !matches!(format.bits_per_sample, 8 | 16 | 24 | 32)
            || chunk_size == 0
            || chunk_size > MAX_CHUNK
        {
            return Err(invalid(DAMAGED));
        }
        let mut file_id = [0u8; 16];
        file_id.copy_from_slice(&raw[24..40]);
        Ok(Self { format, chunk_size, raw, file_id })
    }

    fn cipher(&self, master: &Key) -> ChaCha20Poly1305 {
        let k = master.derive_with_salt(&self.file_id, AUDIO_PURPOSE);
        ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(k.bytes()))
    }
}

fn nonce(index: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(&index.to_le_bytes());
    *Nonce::from_slice(&n)
}

/// Writes a sealed recording. Plaintext is buffered up to [`CHUNK_SIZE`];
/// [`SealedWriter::flush`] seals and writes whatever is buffered.
pub struct SealedWriter<W: Write> {
    out: W,
    cipher: ChaCha20Poly1305,
    aad: [u8; HEADER_LEN],
    index: u64,
    buf: Vec<u8>,
    chunk: usize,
    plaintext: u64,
}

impl SealedWriter<BufWriter<File>> {
    /// Creates (or replaces) `path`.
    pub fn create(path: &Path, key: &Key, format: AudioFormat) -> io::Result<Self> {
        Self::new(BufWriter::with_capacity(CHUNK_SIZE + 64, File::create(path)?), key, format)
    }
}

impl<W: Write> SealedWriter<W> {
    pub fn new(out: W, key: &Key, format: AudioFormat) -> io::Result<Self> {
        Self::with_chunk_size(out, key, format, CHUNK_SIZE)
    }

    fn with_chunk_size(mut out: W, key: &Key, format: AudioFormat, chunk: usize) -> io::Result<Self> {
        let header = Header::new(format, chunk as u32)?;
        out.write_all(&header.raw)?;
        Ok(Self {
            cipher: header.cipher(key),
            aad: header.raw,
            out,
            index: 0,
            buf: Vec::with_capacity(chunk + TAG_LEN),
            chunk,
            plaintext: 0,
        })
    }

    pub fn write_all(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let n = (self.chunk - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..n]);
            data = &data[n..];
            self.plaintext += n as u64;
            if self.buf.len() == self.chunk {
                self.seal()?;
            }
        }
        Ok(())
    }

    /// Little-endian 16-bit samples.
    pub fn write_i16(&mut self, samples: &[i16]) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        self.write_all(&bytes)
    }

    fn seal(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let len = self.buf.len() as u32;
        self.cipher
            .encrypt_in_place(&nonce(self.index), &self.aad, &mut self.buf)
            .map_err(|_| io::Error::other("encryption failed"))?;
        // One write per chunk, so a reader rarely sees half of one (and
        // copes when it does).
        let mut framed = Vec::with_capacity(LEN_PREFIX + self.buf.len());
        framed.extend_from_slice(&len.to_le_bytes());
        framed.extend_from_slice(&self.buf);
        self.out.write_all(&framed)?;
        self.index += 1;
        self.buf.clear();
        Ok(())
    }

    /// Seals what is buffered and pushes it to the file.
    pub fn flush(&mut self) -> io::Result<()> {
        self.seal()?;
        self.out.flush()
    }

    /// Plaintext bytes written so far.
    pub fn plaintext_len(&self) -> u64 {
        self.plaintext
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.flush()?;
        Ok(self.out)
    }
}

#[derive(Debug, Clone, Copy)]
struct ChunkPos {
    file_off: u64,
    plain_off: u64,
    len: u32,
}

/// Reads a sealed recording as its plaintext PCM bytes (`Read + Seek`).
pub struct SealedReader<R: Read + Seek> {
    inner: R,
    cipher: ChaCha20Poly1305,
    aad: [u8; HEADER_LEN],
    format: AudioFormat,
    chunks: Vec<ChunkPos>,
    total: u64,
    pos: u64,
    cur: Option<(usize, Vec<u8>)>,
}

impl SealedReader<File> {
    pub fn open(path: &Path, key: &Key) -> io::Result<Self> {
        Self::new(File::open(path)?, key)
    }
}

impl<R: Read + Seek> SealedReader<R> {
    /// Reads the header and indexes the complete chunks. A chunk cut short
    /// (a recording in progress, or a crash) ends the file.
    pub fn new(mut inner: R, key: &Key) -> io::Result<Self> {
        let mut raw = [0u8; HEADER_LEN];
        inner.seek(SeekFrom::Start(0))?;
        inner.read_exact(&mut raw).map_err(|_| invalid("not a sealed Wisp recording"))?;
        let header = Header::parse(raw)?;
        let file_len = inner.seek(SeekFrom::End(0))?;
        let mut chunks = Vec::new();
        let (mut off, mut plain) = (HEADER_LEN as u64, 0u64);
        while off + LEN_PREFIX as u64 <= file_len {
            inner.seek(SeekFrom::Start(off))?;
            let mut l = [0u8; 4];
            inner.read_exact(&mut l)?;
            let len = u32::from_le_bytes(l);
            if len == 0 || len > header.chunk_size {
                return Err(invalid(DAMAGED));
            }
            let next = off + (LEN_PREFIX + len as usize + TAG_LEN) as u64;
            if next > file_len {
                break; // torn tail
            }
            chunks.push(ChunkPos { file_off: off, plain_off: plain, len });
            off = next;
            plain += len as u64;
        }
        let mut r = Self {
            cipher: header.cipher(key),
            aad: header.raw,
            format: header.format,
            inner,
            chunks,
            total: plain,
            pos: 0,
            cur: None,
        };
        // Fail now, with a clear message, if the key is wrong.
        if !r.chunks.is_empty() {
            r.load(0)?;
        }
        Ok(r)
    }

    pub fn format(&self) -> AudioFormat {
        self.format
    }

    /// Plaintext bytes in the complete chunks.
    pub fn len(&self) -> u64 {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    fn load(&mut self, i: usize) -> io::Result<()> {
        if matches!(&self.cur, Some((c, _)) if *c == i) {
            return Ok(());
        }
        let c = self.chunks[i];
        let mut buf = vec![0u8; c.len as usize + TAG_LEN];
        self.inner.seek(SeekFrom::Start(c.file_off + LEN_PREFIX as u64))?;
        self.inner.read_exact(&mut buf)?;
        self.cipher.decrypt_in_place(&nonce(i as u64), &self.aad, &mut buf).map_err(|_| invalid(DAMAGED))?;
        self.cur = Some((i, buf));
        Ok(())
    }

    fn chunk_at(&self, pos: u64) -> usize {
        if let Some((c, _)) = &self.cur {
            let p = self.chunks[*c];
            if pos >= p.plain_off && pos < p.plain_off + p.len as u64 {
                return *c;
            }
        }
        self.chunks.partition_point(|c| c.plain_off + c.len as u64 <= pos)
    }
}

impl<R: Read + Seek> Read for SealedReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.total || out.is_empty() {
            return Ok(0);
        }
        let i = self.chunk_at(self.pos);
        self.load(i)?;
        let start = self.chunks[i].plain_off;
        let data = &self.cur.as_ref().expect("loaded").1;
        let from = (self.pos - start) as usize;
        let n = (data.len() - from).min(out.len());
        out[..n].copy_from_slice(&data[from..from + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

fn seek_to(pos: u64, len: u64, to: SeekFrom) -> io::Result<u64> {
    let next = match to {
        SeekFrom::Start(p) => p as i128,
        SeekFrom::End(d) => len as i128 + d as i128,
        SeekFrom::Current(d) => pos as i128 + d as i128,
    };
    if next < 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
    }
    Ok(next as u64)
}

impl<R: Read + Seek> Seek for SealedReader<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = seek_to(self.pos, self.total, to)?;
        Ok(self.pos)
    }
}

// ---------------------------------------------------------------------------
// Reading audio as WAV
// ---------------------------------------------------------------------------

const WAV_HEADER: usize = 44;

/// A sealed recording presented as a standard WAV file (a 44-byte header
/// followed by the decrypted PCM), for `hound` and for playback.
pub struct WavStream<R: Read + Seek> {
    inner: SealedReader<R>,
    header: [u8; WAV_HEADER],
    data_len: u64,
    pos: u64,
}

impl<R: Read + Seek> WavStream<R> {
    pub fn new(inner: SealedReader<R>) -> Self {
        let f = inner.format();
        let align = f.block_align();
        let data_len = (inner.len() / align * align).min(u32::MAX as u64 - WAV_HEADER as u64);
        let mut h = [0u8; WAV_HEADER];
        h[0..4].copy_from_slice(b"RIFF");
        h[4..8].copy_from_slice(&((36 + data_len) as u32).to_le_bytes());
        h[8..16].copy_from_slice(b"WAVEfmt ");
        h[16..20].copy_from_slice(&16u32.to_le_bytes());
        h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
        h[22..24].copy_from_slice(&f.channels.to_le_bytes());
        h[24..28].copy_from_slice(&f.sample_rate.to_le_bytes());
        h[28..32].copy_from_slice(&((f.sample_rate as u64 * align) as u32).to_le_bytes());
        h[32..34].copy_from_slice(&(align as u16).to_le_bytes());
        h[34..36].copy_from_slice(&f.bits_per_sample.to_le_bytes());
        h[36..40].copy_from_slice(b"data");
        h[40..44].copy_from_slice(&(data_len as u32).to_le_bytes());
        Self { inner, header: h, data_len, pos: 0 }
    }

    /// Total size of the virtual WAV file in bytes.
    pub fn len(&self) -> u64 {
        WAV_HEADER as u64 + self.data_len
    }

    pub fn is_empty(&self) -> bool {
        self.data_len == 0
    }

    pub fn format(&self) -> AudioFormat {
        self.inner.format()
    }
}

impl<R: Read + Seek> Read for WavStream<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len() || out.is_empty() {
            return Ok(0);
        }
        if self.pos < WAV_HEADER as u64 {
            let from = self.pos as usize;
            let n = (WAV_HEADER - from).min(out.len());
            out[..n].copy_from_slice(&self.header[from..from + n]);
            self.pos += n as u64;
            return Ok(n);
        }
        let left = (self.len() - self.pos) as usize;
        let want = out.len().min(left);
        self.inner.seek(SeekFrom::Start(self.pos - WAV_HEADER as u64))?;
        let n = self.inner.read(&mut out[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for WavStream<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = seek_to(self.pos, self.len(), to)?;
        Ok(self.pos)
    }
}

/// An audio file opened for reading: a plain WAV, or a sealed recording
/// shown as one.
pub enum AudioReader {
    Plain(BufReader<File>),
    Sealed(Box<BufReader<WavStream<File>>>),
}

impl Read for AudioReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            AudioReader::Plain(r) => r.read(out),
            AudioReader::Sealed(r) => r.read(out),
        }
    }
}

impl Seek for AudioReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match self {
            AudioReader::Plain(r) => r.seek(to),
            AudioReader::Sealed(r) => r.seek(to),
        }
    }
}

impl AudioReader {
    /// Size in bytes of the WAV this reader presents.
    pub fn wav_len(&mut self) -> io::Result<u64> {
        match self {
            AudioReader::Plain(r) => r.get_ref().metadata().map(|m| m.len()),
            AudioReader::Sealed(r) => Ok(r.get_ref().len()),
        }
    }
}

/// Whether `path` is a sealed recording (by its first bytes).
pub fn is_sealed(path: &Path) -> io::Result<bool> {
    let mut f = File::open(path)?;
    let mut m = [0u8; 8];
    match f.read_exact(&mut m) {
        Ok(()) => Ok(&m == MAGIC),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// Opens a recording, sealed (with the installed key) or plain.
pub fn open_audio(path: &Path) -> io::Result<AudioReader> {
    open_audio_with(path, installed())
}

pub fn open_audio_with(path: &Path, key: Option<&Key>) -> io::Result<AudioReader> {
    if is_sealed(path)? {
        let key = key.ok_or_else(|| io::Error::other("this recording is encrypted and Wisp's key isn't loaded"))?;
        let r = SealedReader::open(path, key)?;
        Ok(AudioReader::Sealed(Box::new(BufReader::with_capacity(CHUNK_SIZE, WavStream::new(r)))))
    } else {
        Ok(AudioReader::Plain(BufReader::new(File::open(path)?)))
    }
}

/// Opens a recording as a `hound` reader.
pub fn open_wav(path: &Path) -> Result<hound::WavReader<AudioReader>, hound::Error> {
    hound::WavReader::new(open_audio(path)?)
}

/// The path a plain recording gets once sealed: `x.wav` → `x.wav.enc`.
pub fn sealed_path(plain: &Path) -> PathBuf {
    let name = plain.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    plain.with_file_name(format!("{name}.{SEALED_EXTENSION}"))
}

/// Encrypts a plain 16-bit WAV into `dst` (via a temporary file, renamed
/// into place once it reads back identically). The source is left alone.
/// Returns the number of PCM bytes sealed.
pub fn seal_wav_file(src: &Path, dst: &Path, key: &Key) -> io::Result<u64> {
    let to_io = |e: hound::Error| match e {
        hound::Error::IoError(e) => e,
        other => invalid(&other.to_string()),
    };
    let mut reader = hound::WavReader::open(src).map_err(to_io)?;
    let spec = reader.spec();
    if spec.sample_format != hound::SampleFormat::Int || spec.bits_per_sample != 16 {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "only 16-bit recordings can be encrypted"));
    }
    let format = AudioFormat { sample_rate: spec.sample_rate, channels: spec.channels, bits_per_sample: 16 };
    let tmp = dst.with_extension("enc.part");
    let result = (|| {
        let mut w = SealedWriter::create(&tmp, key, format)?;
        let mut hash = Sha256::new();
        let mut block = Vec::with_capacity(CHUNK_SIZE);
        for s in reader.samples::<i16>() {
            block.extend_from_slice(&s.map_err(to_io)?.to_le_bytes());
            if block.len() >= CHUNK_SIZE {
                hash.update(&block);
                w.write_all(&block)?;
                block.clear();
            }
        }
        hash.update(&block);
        w.write_all(&block)?;
        let written = w.plaintext_len();
        let file = w.finish()?.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);

        // Read it back before anything relies on it.
        let mut r = SealedReader::open(&tmp, key)?;
        let mut check = Sha256::new();
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            check.update(&buf[..n]);
        }
        if r.len() != written || check.finalize() != hash.finalize() {
            return Err(invalid("the encrypted copy didn't match the recording"));
        }
        std::fs::rename(&tmp, dst)?;
        Ok(written)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

// ---------------------------------------------------------------------------
// Moving data to another computer
// ---------------------------------------------------------------------------

/// Copies a sealed recording, opening it with `from` and sealing it again
/// with `to` (a backup restored on another computer, which has its own key).
/// Returns the plaintext bytes copied.
pub fn reseal(src: &Path, from: &Key, dst: &Path, to: &Key) -> io::Result<u64> {
    let mut r = SealedReader::open(src, from)?;
    let mut w = SealedWriter::create(dst, to, r.format())?;
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
    }
    let copied = w.plaintext_len();
    w.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    Ok(copied)
}

/// Argon2id settings for a password-locked key: 64 MiB, 3 passes.
const PW_MEMORY_KIB: u32 = 64 * 1024;
const PW_PASSES: u32 = 3;
const PW_LANES: u32 = 1;
const PW_PREFIX: &str = "wisp-key-v1";

/// Why a password-locked key couldn't be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordError {
    /// The text isn't a locked key (or its settings are out of range).
    Damaged,
    /// The password doesn't open it.
    WrongPassword,
}

fn password_cipher(password: &str, salt: &[u8], m: u32, t: u32, p: u32) -> Option<ChaCha20Poly1305> {
    let params = argon2::Params::new(m, t, p, Some(32)).ok()?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut k = zeroize::Zeroizing::new([0u8; 32]);
    a.hash_password_into(password.as_bytes(), salt, k.as_mut()).ok()?;
    Some(ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(k.as_ref())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Locks `key` with a password (Argon2id, then ChaCha20-Poly1305), as one
/// line of text: `wisp-key-v1$m$t$p$salt$nonce$sealed`.
pub fn lock_with_password(key: &Key, password: &str) -> io::Result<String> {
    let mut salt = [0u8; 16];
    let mut n = [0u8; 12];
    getrandom::fill(&mut salt).and_then(|_| getrandom::fill(&mut n)).map_err(|e| io::Error::other(format!("no secure random numbers: {e}")))?;
    let cipher = password_cipher(password, &salt, PW_MEMORY_KIB, PW_PASSES, PW_LANES).ok_or_else(|| io::Error::other("password key failed"))?;
    let mut sealed = key.0.to_vec();
    cipher
        .encrypt_in_place(Nonce::from_slice(&n), PW_PREFIX.as_bytes(), &mut sealed)
        .map_err(|_| io::Error::other("sealing the key failed"))?;
    Ok(format!("{PW_PREFIX}${PW_MEMORY_KIB}${PW_PASSES}${PW_LANES}${}${}${}", hex(&salt), hex(&n), hex(&sealed)))
}

/// Opens a key locked by [`lock_with_password`].
pub fn unlock_with_password(text: &str, password: &str) -> Result<Key, PasswordError> {
    let parts: Vec<&str> = text.trim().split('$').collect();
    let [prefix, m, t, p, salt, n, sealed] = parts[..] else { return Err(PasswordError::Damaged) };
    if prefix != PW_PREFIX {
        return Err(PasswordError::Damaged);
    }
    let num = |s: &str| s.parse::<u32>().map_err(|_| PasswordError::Damaged);
    let (m, t, p) = (num(m)?, num(t)?, num(p)?);
    // A file from elsewhere can't ask for absurd work or memory.
    if !(8 * 1024..=1024 * 1024).contains(&m) || !(1..=10).contains(&t) || !(1..=8).contains(&p) {
        return Err(PasswordError::Damaged);
    }
    let salt = unhex(salt).filter(|s| s.len() == 16).ok_or(PasswordError::Damaged)?;
    let n = unhex(n).filter(|s| s.len() == 12).ok_or(PasswordError::Damaged)?;
    let mut sealed = unhex(sealed).filter(|s| s.len() == 32 + TAG_LEN).ok_or(PasswordError::Damaged)?;
    let cipher = password_cipher(password, &salt, m, t, p).ok_or(PasswordError::Damaged)?;
    cipher
        .decrypt_in_place(Nonce::from_slice(&n), PW_PREFIX.as_bytes(), &mut sealed)
        .map_err(|_| PasswordError::WrongPassword)?;
    let mut k = [0u8; 32];
    k.copy_from_slice(&sealed);
    sealed.zeroize();
    Ok(Key(k))
}

#[cfg(test)]
mod tests;
