//! Reads KeePass databases (`.kdbx`, versions 3.1 and 4) with their master
//! password, and KeePass's unencrypted XML export.
//!
//! The database is decrypted here, in memory that is wiped when dropped:
//! the key is derived with the file's own settings (AES-KDF, Argon2d or
//! Argon2id), version 4's header and blocks are checked with HMAC-SHA256
//! before anything is decrypted, and version 3.1's with its start bytes
//! and block hashes. Twofish and key files aren't supported; KeePass can
//! export such a database as XML instead.

use std::io::Read;

use aes::Aes256;
use aes::cipher::{
    BlockCipherEncrypt, BlockModeDecrypt, KeyInit, KeyIvInit, StreamCipher, block_padding::Pkcs7,
};
use hmac::{Hmac, Mac};
use quick_xml::events::Event;
use sha2::{Digest, Sha256, Sha512};
use vault_core::{FieldKind, ItemType};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::import::Parsed;
use crate::import_apps::{Collected, Draft, iso_ms};

/// The first eight bytes of every KeePass 2 database.
const SIGNATURE: [u8; 8] = [0x03, 0xD9, 0xA2, 0x9A, 0x67, 0xFB, 0x4B, 0xB5];

const CIPHER_AES256: [u8; 16] = [
    0x31, 0xc1, 0xf2, 0xe6, 0xbf, 0x71, 0x43, 0x50, 0xbe, 0x58, 0x05, 0x21, 0x6a, 0xfc, 0x5a, 0xff,
];
const CIPHER_CHACHA20: [u8; 16] = [
    0xd6, 0x03, 0x8a, 0x2b, 0x8b, 0x6f, 0x4c, 0xb5, 0xa5, 0x24, 0x33, 0x9a, 0x31, 0xdb, 0xb5, 0x9a,
];
const KDF_AES: [u8; 16] = [
    0xc9, 0xd9, 0xf3, 0x9a, 0x62, 0x8a, 0x44, 0x60, 0xbf, 0x74, 0x0d, 0x08, 0xc1, 0x8a, 0x4f, 0xea,
];
const KDF_ARGON2D: [u8; 16] = [
    0xef, 0x63, 0x6d, 0xdf, 0x8c, 0x29, 0x44, 0x4b, 0x91, 0xf7, 0xa9, 0xa4, 0x03, 0xe3, 0x0a, 0x0c,
];
const KDF_ARGON2ID: [u8; 16] = [
    0x9e, 0x29, 0x8b, 0x19, 0x56, 0xdb, 0x47, 0x73, 0xb2, 0x3d, 0xfc, 0x3e, 0xc6, 0xf0, 0xa1, 0xe6,
];

/// Settings beyond these would take too long or too much memory, and are
/// refused rather than tried.
const MAX_AES_ROUNDS: u64 = 1_000_000_000;
const MAX_ARGON2_BYTES: u64 = 1 << 30;
const MAX_ARGON2_PASSES: u64 = 10_000;
const MAX_ARGON2_LANES: u32 = 64;
/// Largest database once decompressed.
const MAX_XML_BYTES: u64 = 256 << 20;

/// Seconds from 0001-01-01 to 1970-01-01, for version 4's times.
const UNIX_EPOCH_SECONDS: i64 = 62_135_596_800;

/// Whether `bytes` are a KeePass database.
#[must_use]
pub fn is_kdbx(bytes: &[u8]) -> bool {
    bytes.starts_with(&SIGNATURE)
}

/// Whether `bytes` are a KeePass XML export.
#[must_use]
pub fn is_xml(bytes: &[u8]) -> bool {
    let head = bytes.get(..bytes.len().min(4096)).unwrap_or_default();
    head.windows(12).any(|w| w == b"<KeePassFile")
}

const BAD: AppError = AppError::ImportUnreadable;

/// Reads a file from front to back.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], AppError> {
        let end = self.at.checked_add(n).ok_or(BAD)?;
        let out = self.bytes.get(self.at..end).ok_or(BAD)?;
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], AppError> {
        self.take(N)?.try_into().map_err(|_| BAD)
    }

    fn u8(&mut self) -> Result<u8, AppError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, AppError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, AppError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn len32(&mut self) -> Result<usize, AppError> {
        usize::try_from(self.u32()?).map_err(|_| BAD)
    }

    fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }
}

fn u32_of(bytes: &[u8]) -> Result<u32, AppError> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| BAD)?))
}

fn u64_of(bytes: &[u8]) -> Result<u64, AppError> {
    Ok(u64::from_le_bytes(bytes.try_into().map_err(|_| BAD)?))
}

/// How the file derives its key from the password.
enum Kdf {
    Aes {
        seed: Vec<u8>,
        rounds: u64,
    },
    Argon2 {
        algorithm: argon2::Algorithm,
        salt: Vec<u8>,
        memory_bytes: u64,
        passes: u64,
        lanes: u32,
        version: u32,
    },
}

/// Version 4's key derivation settings, a "variant dictionary".
fn kdf_parameters(bytes: &[u8]) -> Result<Kdf, AppError> {
    let mut r = Cursor::new(bytes);
    if r.u16()? >> 8 != 1 {
        return Err(AppError::KeePassUnsupported);
    }
    let mut values: Vec<(Vec<u8>, &[u8])> = Vec::new();
    loop {
        let kind = r.u8()?;
        if kind == 0 {
            break;
        }
        let name_len = r.len32()?;
        let name = r.take(name_len)?.to_vec();
        let value_len = r.len32()?;
        values.push((name, r.take(value_len)?));
    }
    let get = |name: &str| {
        values
            .iter()
            .find(|(n, _)| n == name.as_bytes())
            .map(|(_, v)| *v)
            .ok_or(BAD)
    };
    let uuid: [u8; 16] = get("$UUID")?.try_into().map_err(|_| BAD)?;
    if uuid == KDF_AES {
        return Ok(Kdf::Aes {
            seed: get("S")?.to_vec(),
            rounds: u64_of(get("R")?)?,
        });
    }
    let algorithm = match uuid {
        KDF_ARGON2D => argon2::Algorithm::Argon2d,
        KDF_ARGON2ID => argon2::Algorithm::Argon2id,
        _ => return Err(AppError::KeePassUnsupported),
    };
    // A secret key or associated data is a setting KeePass doesn't offer.
    if get("K").is_ok() || get("A").is_ok() {
        return Err(AppError::KeePassUnsupported);
    }
    Ok(Kdf::Argon2 {
        algorithm,
        salt: get("S")?.to_vec(),
        memory_bytes: u64_of(get("M")?)?,
        passes: u64_of(get("I")?)?,
        lanes: u32_of(get("P")?)?,
        version: u32_of(get("V")?)?,
    })
}

/// Turns the composite key into the transformed key.
fn transform(composite: &[u8; 32], kdf: &Kdf) -> Result<Zeroizing<[u8; 32]>, AppError> {
    let mut out = Zeroizing::new([0_u8; 32]);
    match kdf {
        Kdf::Aes { seed, rounds } => {
            if *rounds > MAX_AES_ROUNDS {
                return Err(AppError::KeePassUnsupported);
            }
            let cipher = Aes256::new_from_slice(seed).map_err(|_| BAD)?;
            let first: [u8; 16] = *composite.first_chunk().ok_or(BAD)?;
            let last: [u8; 16] = *composite.last_chunk().ok_or(BAD)?;
            let mut blocks = [aes::Block::from(first), aes::Block::from(last)];
            for _ in 0..*rounds {
                cipher.encrypt_blocks(&mut blocks);
            }
            let mut hash = Sha256::new();
            for block in &mut blocks {
                hash.update(*block);
                block.fill(0);
            }
            out.copy_from_slice(&hash.finalize());
        }
        Kdf::Argon2 {
            algorithm,
            salt,
            memory_bytes,
            passes,
            lanes,
            version,
        } => {
            if *memory_bytes > MAX_ARGON2_BYTES
                || *passes > MAX_ARGON2_PASSES
                || *lanes > MAX_ARGON2_LANES
            {
                return Err(AppError::KeePassUnsupported);
            }
            let version = match version {
                0x10 => argon2::Version::V0x10,
                0x13 => argon2::Version::V0x13,
                _ => return Err(AppError::KeePassUnsupported),
            };
            let memory_kib = u32::try_from(memory_bytes / 1024).map_err(|_| BAD)?;
            let passes = u32::try_from(*passes).map_err(|_| BAD)?;
            let params = argon2::Params::new(memory_kib, passes, *lanes, Some(32))
                .map_err(|_| AppError::KeePassUnsupported)?;
            argon2::Argon2::new(*algorithm, version, params)
                .hash_password_into(composite, salt, out.as_mut())
                .map_err(|_| AppError::KeePassUnsupported)?;
        }
    }
    Ok(out)
}

/// Decrypts the protected values (passwords and other hidden strings)
/// inside the XML, in the order they appear.
pub enum Protector {
    /// KeePass 3 files.
    Salsa20(Box<salsa20::Salsa20>),
    /// KeePass 4 files.
    ChaCha20(Box<chacha20::ChaCha20>),
}

impl Protector {
    fn new(id: u32, key: &[u8]) -> Result<Option<Self>, AppError> {
        match id {
            0 => Ok(None),
            2 => {
                let key = Zeroizing::new(Sha256::digest(key));
                let nonce = [0xE8, 0x30, 0x09, 0x4B, 0x97, 0x20, 0x5D, 0x2A];
                let cipher = salsa20::Salsa20::new_from_slices(&key, &nonce).map_err(|_| BAD)?;
                Ok(Some(Self::Salsa20(Box::new(cipher))))
            }
            3 => {
                let hash = Zeroizing::new(Sha512::digest(key));
                let (key, nonce) = (hash.get(..32).ok_or(BAD)?, hash.get(32..44).ok_or(BAD)?);
                let cipher = chacha20::ChaCha20::new_from_slices(key, nonce).map_err(|_| BAD)?;
                Ok(Some(Self::ChaCha20(Box::new(cipher))))
            }
            _ => Err(AppError::KeePassUnsupported),
        }
    }

    fn apply(&mut self, data: &mut [u8]) {
        match self {
            Self::Salsa20(c) => c.apply_keystream(data),
            Self::ChaCha20(c) => c.apply_keystream(data),
        }
    }
}

/// The outer header's fields, as far as they are needed.
#[derive(Default)]
struct Header {
    cipher: Option<[u8; 16]>,
    compressed: bool,
    master_seed: Vec<u8>,
    iv: Vec<u8>,
    // Version 3.1 only.
    transform_seed: Vec<u8>,
    transform_rounds: u64,
    protected_stream_key: Zeroizing<Vec<u8>>,
    stream_start: Vec<u8>,
    inner_stream: u32,
    // Version 4 only.
    kdf: Option<Vec<u8>>,
}

/// Decrypts the payload with the file's cipher.
fn decrypt(header: &Header, key: &[u8], data: &mut Zeroizing<Vec<u8>>) -> Result<(), AppError> {
    match header.cipher {
        Some(CIPHER_AES256) => {
            let plain = cbc::Decryptor::<Aes256>::new_from_slices(key, &header.iv)
                .map_err(|_| BAD)?
                .decrypt_padded::<Pkcs7>(data)
                .map_err(|_| AppError::WrongKeePassPassword)?
                .len();
            data.truncate(plain);
            Ok(())
        }
        Some(CIPHER_CHACHA20) => {
            chacha20::ChaCha20::new_from_slices(key, &header.iv)
                .map_err(|_| BAD)?
                .apply_keystream(data);
            Ok(())
        }
        _ => Err(AppError::KeePassUnsupported),
    }
}

fn gunzip(data: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
    let mut out = Zeroizing::new(Vec::new());
    flate2::read::GzDecoder::new(data)
        .take(MAX_XML_BYTES.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|_| BAD)?;
    if u64::try_from(out.len()).unwrap_or(u64::MAX) > MAX_XML_BYTES {
        return Err(AppError::ImportTooLarge);
    }
    Ok(out)
}

/// Version 4's key for HMAC block `index` (`u64::MAX` for the header).
fn block_key(base: &[u8], index: u64) -> Zeroizing<Vec<u8>> {
    let mut hash = Sha512::new();
    hash.update(index.to_le_bytes());
    hash.update(base);
    Zeroizing::new(hash.finalize().to_vec())
}

fn hmac(key: &[u8]) -> Result<Hmac<Sha256>, AppError> {
    <Hmac<Sha256> as KeyInit>::new_from_slice(key).map_err(|_| BAD)
}

/// Opens a KeePass database with its master password, returning the XML
/// inside and what decrypts its protected values.
fn open(bytes: &[u8], password: &str) -> Result<(Zeroizing<Vec<u8>>, Option<Protector>), AppError> {
    let mut r = Cursor::new(bytes);
    if r.take(8)? != SIGNATURE {
        return Err(BAD);
    }
    let _minor = r.u16()?;
    let v4 = match r.u16()? {
        3 => false,
        4 => true,
        _ => return Err(AppError::KeePassUnsupported),
    };
    let mut h = Header::default();
    loop {
        let id = r.u8()?;
        let len = if v4 {
            r.len32()?
        } else {
            usize::from(r.u16()?)
        };
        let data = r.take(len)?;
        match id {
            0 => break,
            2 => h.cipher = Some(data.try_into().map_err(|_| BAD)?),
            3 => h.compressed = u32_of(data)? == 1,
            4 => h.master_seed = data.to_vec(),
            5 => h.transform_seed = data.to_vec(),
            6 => h.transform_rounds = u64_of(data)?,
            7 => h.iv = data.to_vec(),
            8 => h.protected_stream_key = Zeroizing::new(data.to_vec()),
            9 => h.stream_start = data.to_vec(),
            10 => h.inner_stream = u32_of(data)?,
            11 => h.kdf = Some(data.to_vec()),
            _ => {}
        }
    }
    let header_end = r.at;
    if h.master_seed.len() != 32 {
        return Err(BAD);
    }

    // Only a password: the composite key is the hash of its hash.
    let composite: [u8; 32] = Sha256::digest(Sha256::digest(password.as_bytes())).into();
    let composite = Zeroizing::new(composite);
    let kdf = if v4 {
        kdf_parameters(h.kdf.as_deref().ok_or(BAD)?)?
    } else {
        Kdf::Aes {
            seed: h.transform_seed.clone(),
            rounds: h.transform_rounds,
        }
    };
    let transformed = transform(&composite, &kdf)?;
    let mut key = Sha256::new();
    key.update(&h.master_seed);
    key.update(transformed.as_ref());
    let key = Zeroizing::new(key.finalize());

    if v4 {
        let header = bytes.get(..header_end).ok_or(BAD)?;
        if r.take(32)? != Sha256::digest(header).as_slice() {
            return Err(BAD);
        }
        let mut base = Sha512::new();
        base.update(&h.master_seed);
        base.update(transformed.as_ref());
        base.update([1]);
        let base = Zeroizing::new(base.finalize());
        let mut mac = hmac(&block_key(&base, u64::MAX))?;
        mac.update(header);
        mac.verify_slice(r.take(32)?)
            .map_err(|_| AppError::WrongKeePassPassword)?;

        let mut payload = Zeroizing::new(Vec::new());
        for index in 0_u64.. {
            let tag = r.take(32)?;
            let size = r.u32()?;
            let block = r.take(usize::try_from(size).map_err(|_| BAD)?)?;
            let mut mac = hmac(&block_key(&base, index))?;
            mac.update(&index.to_le_bytes());
            mac.update(&size.to_le_bytes());
            mac.update(block);
            mac.verify_slice(tag).map_err(|_| BAD)?;
            if size == 0 {
                break;
            }
            payload.extend_from_slice(block);
        }
        decrypt(&h, &key, &mut payload).map_err(|e| match e {
            AppError::WrongKeePassPassword => BAD,
            other => other,
        })?;
        let inner = if h.compressed {
            gunzip(&payload)?
        } else {
            payload
        };
        let mut r = Cursor::new(&inner);
        let mut stream = (0_u32, Zeroizing::new(Vec::new()));
        loop {
            let id = r.u8()?;
            let len = r.len32()?;
            let data = r.take(len)?;
            match id {
                0 => break,
                1 => stream.0 = u32_of(data)?,
                2 => stream.1 = Zeroizing::new(data.to_vec()),
                _ => {}
            }
        }
        let protector = Protector::new(stream.0, &stream.1)?;
        Ok((Zeroizing::new(r.rest().to_vec()), protector))
    } else {
        let mut payload = Zeroizing::new(r.rest().to_vec());
        decrypt(&h, &key, &mut payload)?;
        let mut r = Cursor::new(&payload);
        if h.stream_start.len() != 32 || r.take(32)? != h.stream_start.as_slice() {
            return Err(AppError::WrongKeePassPassword);
        }
        let mut blocks = Zeroizing::new(Vec::new());
        loop {
            let _index = r.u32()?;
            let hash = r.take(32)?;
            let size = r.len32()?;
            if size == 0 {
                break;
            }
            let block = r.take(size)?;
            if Sha256::digest(block).as_slice() != hash {
                return Err(BAD);
            }
            blocks.extend_from_slice(block);
        }
        let xml = if h.compressed {
            gunzip(&blocks)?
        } else {
            blocks
        };
        let protector = Protector::new(h.inner_stream, &h.protected_stream_key)?;
        Ok((xml, protector))
    }
}

/// Opens a KeePass database with its master password and reads it.
///
/// # Errors
///
/// Returns [`AppError::WrongKeePassPassword`], [`AppError::KeePassUnsupported`],
/// [`AppError::ImportUnreadable`] or [`AppError::ImportTooLarge`].
pub fn from_kdbx(bytes: &[u8], password: &str, now_ms: u64) -> Result<Parsed, AppError> {
    let (xml, protector) = open(bytes, password)?;
    from_xml(&xml, protector, now_ms)
}

/// Standard base64 with padding, as KeePass writes it.
fn base64(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(Vec::with_capacity((text.len() / 4).saturating_mul(3)));
    let mut acc = 0_u32;
    let mut bits = 0_u32;
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c.saturating_sub(b'A'),
            b'a'..=b'z' => c.saturating_sub(b'a').saturating_add(26),
            b'0'..=b'9' => c.saturating_sub(b'0').saturating_add(52),
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

/// A KeePass time: ISO 8601 in XML exports and version 3.1, or base64 of
/// seconds since the year 1 in version 4.
fn time_ms(text: &str) -> Option<u64> {
    if text.contains('-') {
        return iso_ms(text);
    }
    let bytes = base64(text)?;
    let seconds = i64::from_le_bytes(bytes.as_slice().try_into().ok()?);
    let unix = seconds.checked_sub(UNIX_EPOCH_SECONDS)?;
    u64::try_from(unix).ok()?.checked_mul(1000)
}

/// One `<Entry>` being read.
#[derive(Default)]
struct Entry {
    strings: Vec<(String, Zeroizing<String>, bool)>,
    tags: String,
    created: Option<u64>,
    modified: Option<u64>,
    expires: bool,
    expiry: Option<u64>,
    /// Old versions: when each was last changed, and its password.
    history: Vec<(u64, Zeroizing<String>)>,
}

impl Entry {
    fn get(&self, key: &str) -> Option<&str> {
        self.strings
            .iter()
            .find(|(k, _, _)| k == key)
            .map(|(_, v, _)| v.as_str())
    }
}

/// Keys whose values are written somewhere other than a custom field.
const KNOWN: &[&str] = &[
    "Title",
    "UserName",
    "Password",
    "URL",
    "Notes",
    "otp",
    "TOTP Seed",
    "TimeOtp-Secret-Base32",
];

fn draft(entry: &Entry, group: &[String]) -> Draft {
    let get = |k| entry.get(k).unwrap_or_default();
    let login = [get("UserName"), get("Password"), get("URL")]
        .iter()
        .any(|v| !v.trim().is_empty());
    let mut d = Draft::new(if login {
        ItemType::Login
    } else {
        ItemType::SecureNote
    });
    d.title(get("Title"));
    d.add(FieldKind::Username, get("UserName"));
    d.add(FieldKind::Password, get("Password"));
    d.add(FieldKind::Url, get("URL"));
    for key in ["otp", "TimeOtp-Secret-Base32", "TOTP Seed"] {
        if !d.has(FieldKind::TotpSecret) {
            d.add(FieldKind::TotpSecret, get(key));
        }
    }
    for (key, value, protected) in &entry.strings {
        if KNOWN.contains(&key.as_str()) {
            continue;
        }
        // KeePassXC's extra websites, and Keepass2Android's.
        if key.starts_with("KP2A_URL") || key.starts_with("URL_") {
            d.custom("Website", value, false);
        } else {
            d.custom(key, value, *protected);
        }
    }
    d.add(FieldKind::Notes, get("Notes"));
    for tag in entry.tags.split([',', ';']) {
        d.tag(tag);
    }
    // The group it's in, below the database's top group.
    if let Some(below) = group.get(1..).filter(|g| !g.is_empty()) {
        d.tag(&below.join("/"));
    }
    if entry.expires
        && let Some(at) = entry.expiry
    {
        d.expires(&crate::health::date_of(at));
    }
    let current = get("Password");
    for (at, old) in &entry.history {
        if old.as_str() != current {
            d.old_password(*at, old);
        }
    }
    d.times(entry.created, entry.modified);
    d
}

/// Reads KeePass XML, from a database (with its `protector`) or an export.
///
/// # Errors
///
/// Returns [`AppError::ImportUnreadable`] or [`AppError::ImportTooLarge`].
pub fn from_xml(
    xml: &[u8],
    mut protector: Option<Protector>,
    now_ms: u64,
) -> Result<Parsed, AppError> {
    let text = std::str::from_utf8(xml).map_err(|_| BAD)?;
    let mut reader = quick_xml::Reader::from_str(text);
    let mut out = Collected::new(
        if protector.is_some() {
            "KeePass"
        } else {
            "KeePass (XML)"
        },
        now_ms,
    );

    let mut path: Vec<String> = Vec::new();
    let mut text = Zeroizing::new(String::new());
    let mut protected = false;
    // Open groups: their names, and whether each is the recycle bin.
    let mut groups: Vec<(String, bool)> = Vec::new();
    let mut group_uuid: Vec<String> = Vec::new();
    let mut recycle_bin: Option<String> = None;
    // Open entries: the current one, and old versions inside <History>.
    let mut entries: Vec<Entry> = Vec::new();
    let mut key = String::new();
    let mut value = Zeroizing::new(String::new());
    let mut value_protected = false;

    loop {
        match reader.read_event().map_err(|_| BAD)? {
            Event::Start(e) => {
                let name = e.name().as_ref().to_owned();
                text.clear();
                protected = e
                    .try_get_attribute("Protected")
                    .ok()
                    .flatten()
                    .and_then(|a| {
                        a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .ok()
                            .map(|v| v == "True")
                    })
                    .unwrap_or(false);
                match name.as_str() {
                    "Group" => {
                        groups.push((String::new(), false));
                        group_uuid.push(String::new());
                    }
                    "Entry" => entries.push(Entry::default()),
                    _ => {}
                }
                path.push(name);
            }
            Event::Empty(_) => {}
            Event::Text(t) => text.push_str(&t.xml10_content()),
            Event::CData(c) => text.push_str(&c.xml10_content()),
            Event::GeneralRef(r) => {
                if let Some(c) = r.resolve_char_ref().map_err(|_| BAD)? {
                    text.push(c);
                } else {
                    let entity = quick_xml::escape::resolve_xml_entity(&r).ok_or(BAD)?;
                    text.push_str(entity);
                }
            }
            Event::End(_) => {
                let name = path.pop().ok_or(BAD)?;
                let parent = path.last().map_or("", String::as_str);
                match (parent, name.as_str()) {
                    ("Meta", "RecycleBinUUID") => recycle_bin = Some(text.trim().to_owned()),
                    ("Group", "Name") => {
                        if let Some(g) = groups.last_mut() {
                            g.0 = text.trim().to_owned();
                        }
                    }
                    ("Group", "UUID") => {
                        let uuid = text.trim().to_owned();
                        let is_bin = recycle_bin.as_deref() == Some(uuid.as_str())
                            && uuid.trim_start_matches('A') != "==";
                        if let Some(g) = groups.last_mut() {
                            g.1 = is_bin;
                        }
                        if let Some(u) = group_uuid.last_mut() {
                            *u = uuid;
                        }
                    }
                    (_, "Group") => {
                        groups.pop();
                        group_uuid.pop();
                    }
                    ("String", "Key") => key = text.trim().to_owned(),
                    ("String", "Value") => {
                        value_protected = protected;
                        if protected && let Some(p) = protector.as_mut() {
                            let mut bytes = base64(&text).ok_or(BAD)?;
                            p.apply(&mut bytes);
                            let plain = std::str::from_utf8(&bytes).map_err(|_| BAD)?;
                            value = Zeroizing::new(plain.to_owned());
                        } else {
                            value = Zeroizing::new(text.as_str().to_owned());
                        }
                    }
                    ("Entry", "String") => {
                        if let Some(entry) = entries.last_mut() {
                            entry.strings.push((
                                core::mem::take(&mut key),
                                core::mem::replace(&mut value, Zeroizing::new(String::new())),
                                value_protected,
                            ));
                        }
                    }
                    ("Entry", "Tags") => {
                        if let Some(entry) = entries.last_mut() {
                            entry.tags = text.trim().to_owned();
                        }
                    }
                    ("Times", field) => {
                        if let Some(entry) = entries.last_mut() {
                            let at = time_ms(text.trim());
                            match field {
                                "CreationTime" => entry.created = at,
                                "LastModificationTime" => entry.modified = at,
                                "ExpiryTime" => entry.expiry = at,
                                "Expires" => entry.expires = text.trim() == "True",
                                _ => {}
                            }
                        }
                    }
                    ("History", "Entry") => {
                        let old = entries.pop().ok_or(BAD)?;
                        if let (Some(entry), Some(password)) =
                            (entries.last_mut(), old.get("Password"))
                        {
                            entry.history.push((
                                old.modified.unwrap_or(0),
                                Zeroizing::new(password.to_owned()),
                            ));
                        }
                    }
                    (_, "Entry") => {
                        let entry = entries.pop().ok_or(BAD)?;
                        // Entries in KeePass's recycle bin aren't brought over.
                        if groups.iter().any(|(_, bin)| *bin) {
                            out.skip();
                        } else {
                            let names: Vec<String> =
                                groups.iter().map(|(n, _)| n.clone()).collect();
                            out.push(draft(&entry, &names))?;
                        }
                    }
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out.finish()
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
mod tests {
    use super::*;
    use aes::cipher::BlockModeEncrypt;
    use std::io::Write;

    const NOW: u64 = 1_798_761_600_000;

    /// The XML inside a database, with the password protected by `seal`.
    fn xml(seal: &mut dyn FnMut(&str) -> String) -> String {
        // In the order they appear: the stream runs through them in turn.
        let pw = seal("hunter2-new");
        let pin = seal("4321");
        let old = seal("hunter1-old");
        format!(
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<KeePassFile>
 <Meta><Generator>Test</Generator><RecycleBinEnabled>True</RecycleBinEnabled>
  <RecycleBinUUID>BBBBBBBBBBBBBBBBBBBBBA==</RecycleBinUUID></Meta>
 <Root>
  <Group><UUID>AAAAAAAAAAAAAAAAAAAAAQ==</UUID><Name>Database</Name>
   <Group><UUID>AAAAAAAAAAAAAAAAAAAAAg==</UUID><Name>Banking</Name>
    <Entry><UUID>AAAAAAAAAAAAAAAAAAAAAw==</UUID>
     <Times><CreationTime>2025-01-01T00:00:00Z</CreationTime>
      <LastModificationTime>2026-02-01T00:00:00Z</LastModificationTime>
      <ExpiryTime>2027-03-01T00:00:00Z</ExpiryTime><Expires>True</Expires></Times>
     <String><Key>Title</Key><Value>HDFC &amp; Co</Value></String>
     <String><Key>UserName</Key><Value>arivera</Value></String>
     <String><Key>Password</Key><Value Protected="True">{pw}</Value></String>
     <String><Key>URL</Key><Value>https://netbanking.hdfcbank.com</Value></String>
     <String><Key>Notes</Key><Value>line one
line two</Value></String>
     <String><Key>PIN</Key><Value Protected="True">{pin}</Value></String>
     <String><Key>otp</Key><Value>otpauth://totp/x?secret=JBSWY3DPEHPK3PXP</Value></String>
     <Tags>money;india</Tags>
     <History>
      <Entry><UUID>AAAAAAAAAAAAAAAAAAAAAw==</UUID>
       <Times><LastModificationTime>2025-06-01T00:00:00Z</LastModificationTime></Times>
       <String><Key>Title</Key><Value>HDFC</Value></String>
       <String><Key>Password</Key><Value Protected="True">{old}</Value></String>
      </Entry>
     </History>
    </Entry>
   </Group>
   <Entry><UUID>AAAAAAAAAAAAAAAAAAAABA==</UUID>
    <String><Key>Title</Key><Value>Door code</Value></String>
    <String><Key>Notes</Key><Value>1234</Value></String>
   </Entry>
   <Group><UUID>BBBBBBBBBBBBBBBBBBBBBA==</UUID><Name>Recycle Bin</Name>
    <Entry><UUID>AAAAAAAAAAAAAAAAAAAABQ==</UUID>
     <String><Key>Title</Key><Value>Deleted</Value></String>
     <String><Key>Password</Key><Value>gone</Value></String>
    </Entry>
   </Group>
  </Group>
 </Root>
</KeePassFile>"#
        )
    }

    fn encode64(bytes: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    fn field3(out: &mut Vec<u8>, id: u8, data: &[u8]) {
        out.push(id);
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(data);
    }

    fn field4(out: &mut Vec<u8>, id: u8, data: &[u8]) {
        out.push(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }

    fn composite(password: &str) -> [u8; 32] {
        Sha256::digest(Sha256::digest(password.as_bytes())).into()
    }

    fn aes_cbc(key: &[u8], iv: &[u8], plain: &[u8]) -> Vec<u8> {
        cbc::Encryptor::<Aes256>::new_from_slices(key, iv)
            .unwrap()
            .encrypt_padded_vec::<Pkcs7>(plain)
    }

    /// A version 3.1 database: AES-KDF, AES-256, Salsa20 protection.
    fn kdbx3(password: &str) -> Vec<u8> {
        let (seed, tseed, iv, psk, start) =
            ([1_u8; 32], [2_u8; 32], [3_u8; 16], [4_u8; 32], [5_u8; 32]);
        let mut protector = Protector::new(2, &psk).unwrap().unwrap();
        let body = xml(&mut |v| {
            let mut b = v.as_bytes().to_vec();
            protector.apply(&mut b);
            encode64(&b)
        });
        let mut out = SIGNATURE.to_vec();
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&3_u16.to_le_bytes());
        field3(&mut out, 2, &CIPHER_AES256);
        field3(&mut out, 3, &1_u32.to_le_bytes());
        field3(&mut out, 4, &seed);
        field3(&mut out, 5, &tseed);
        field3(&mut out, 6, &100_u64.to_le_bytes());
        field3(&mut out, 7, &iv);
        field3(&mut out, 8, &psk);
        field3(&mut out, 9, &start);
        field3(&mut out, 10, &2_u32.to_le_bytes());
        field3(&mut out, 0, b"\r\n\r\n");
        let kdf = Kdf::Aes {
            seed: tseed.to_vec(),
            rounds: 100,
        };
        let transformed = transform(&composite(password), &kdf).unwrap();
        let key = Sha256::digest([&seed[..], transformed.as_ref()].concat());
        let packed = gzip(body.as_bytes());
        let mut blocks = Vec::new();
        blocks.extend_from_slice(&0_u32.to_le_bytes());
        blocks.extend_from_slice(&Sha256::digest(&packed));
        blocks.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        blocks.extend_from_slice(&packed);
        blocks.extend_from_slice(&1_u32.to_le_bytes());
        blocks.extend_from_slice(&[0; 32]);
        blocks.extend_from_slice(&0_u32.to_le_bytes());
        let plain = [&start[..], &blocks].concat();
        out.extend_from_slice(&aes_cbc(&key, &iv, &plain));
        out
    }

    /// A version 4 database: Argon2id, ChaCha20, ChaCha20 protection.
    fn kdbx4(password: &str, argon2: bool) -> Vec<u8> {
        let (seed, iv, salt, inner_key) = ([6_u8; 32], [7_u8; 12], [8_u8; 32], [9_u8; 64]);
        let mut kdf = Vec::new();
        kdf.extend_from_slice(&0x0100_u16.to_le_bytes());
        let mut put = |kind: u8, name: &str, value: &[u8]| {
            kdf.push(kind);
            kdf.extend_from_slice(&(name.len() as u32).to_le_bytes());
            kdf.extend_from_slice(name.as_bytes());
            kdf.extend_from_slice(&(value.len() as u32).to_le_bytes());
            kdf.extend_from_slice(value);
        };
        let parameters = if argon2 {
            put(0x42, "$UUID", &KDF_ARGON2ID);
            put(0x42, "S", &salt);
            put(0x04, "P", &1_u32.to_le_bytes());
            put(0x05, "M", &(64_u64 * 1024).to_le_bytes());
            put(0x05, "I", &2_u64.to_le_bytes());
            put(0x04, "V", &0x13_u32.to_le_bytes());
            Kdf::Argon2 {
                algorithm: argon2::Algorithm::Argon2id,
                salt: salt.to_vec(),
                memory_bytes: 64 * 1024,
                passes: 2,
                lanes: 1,
                version: 0x13,
            }
        } else {
            put(0x42, "$UUID", &KDF_AES);
            put(0x42, "S", &salt);
            put(0x05, "R", &50_u64.to_le_bytes());
            Kdf::Aes {
                seed: salt.to_vec(),
                rounds: 50,
            }
        };
        kdf.push(0);
        let mut out = SIGNATURE.to_vec();
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&4_u16.to_le_bytes());
        field4(&mut out, 2, &CIPHER_CHACHA20);
        field4(&mut out, 3, &1_u32.to_le_bytes());
        field4(&mut out, 4, &seed);
        field4(&mut out, 7, &iv);
        field4(&mut out, 11, &kdf);
        field4(&mut out, 0, b"\r\n\r\n");
        let header = out.clone();
        let transformed = transform(&composite(password), &parameters).unwrap();
        let key = Sha256::digest([&seed[..], transformed.as_ref()].concat());
        let base = Sha512::digest([&seed[..], transformed.as_ref(), &[1]].concat());
        out.extend_from_slice(&Sha256::digest(&header));
        let mut mac = hmac(&block_key(&base, u64::MAX)).unwrap();
        mac.update(&header);
        out.extend_from_slice(&mac.finalize().into_bytes());

        let mut protector = Protector::new(3, &inner_key).unwrap().unwrap();
        let body = xml(&mut |v| {
            let mut b = v.as_bytes().to_vec();
            protector.apply(&mut b);
            encode64(&b)
        });
        let mut inner = Vec::new();
        field4(&mut inner, 1, &3_u32.to_le_bytes());
        field4(&mut inner, 2, &inner_key);
        field4(&mut inner, 3, &[1, 0xAA, 0xBB]);
        field4(&mut inner, 0, &[]);
        inner.extend_from_slice(body.as_bytes());
        let mut payload = gzip(&inner);
        chacha20::ChaCha20::new_from_slices(&key, &iv)
            .unwrap()
            .apply_keystream(&mut payload);
        // Two blocks of data, then the empty last one.
        let split = payload.len() / 2;
        for (index, block) in [&payload[..split], &payload[split..], &[][..]]
            .iter()
            .enumerate()
        {
            let index = index as u64;
            let mut mac = hmac(&block_key(&base, index)).unwrap();
            mac.update(&index.to_le_bytes());
            mac.update(&(block.len() as u32).to_le_bytes());
            mac.update(block);
            out.extend_from_slice(&mac.finalize().into_bytes());
            out.extend_from_slice(&(block.len() as u32).to_le_bytes());
            out.extend_from_slice(block);
        }
        out
    }

    fn check(parsed: &Parsed) {
        let items = &parsed.items;
        assert_eq!(items.len(), 2, "the recycle bin's entry is left out");
        assert_eq!(parsed.preview.skipped, 1);
        let hdfc = &items[0];
        let get = |k: FieldKind| {
            hdfc.fields
                .iter()
                .find(|f| f.kind == k)
                .map(|f| f.value.as_str())
        };
        assert_eq!(get(FieldKind::Title), Some("HDFC & Co"));
        assert_eq!(get(FieldKind::Username), Some("arivera"));
        assert_eq!(get(FieldKind::Password), Some("hunter2-new"));
        assert_eq!(get(FieldKind::Notes), Some("line one\nline two"));
        assert!(get(FieldKind::TotpSecret).is_some());
        let pin = hdfc.fields.iter().find(|f| f.label == "PIN").unwrap();
        assert_eq!(
            (pin.value.as_str(), pin.kind),
            ("4321", FieldKind::CustomConcealed)
        );
        assert_eq!(hdfc.tags(), vec!["money", "india", "Banking"]);
        assert_eq!(hdfc.expires(), Some("2027-03-01"));
        let history = hdfc.password_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].1, "hunter1-old");
        assert_eq!(hdfc.created_ms, iso_ms("2025-01-01T00:00:00Z").unwrap());
        let door = &items[1];
        assert_eq!(door.item_type, ItemType::SecureNote);
        assert!(door.tags().is_empty());
    }

    #[test]
    fn version_3_databases_open_with_their_password() {
        let file = kdbx3("correct horse");
        assert!(is_kdbx(&file));
        check(&from_kdbx(&file, "correct horse", NOW).unwrap());
        assert!(matches!(
            from_kdbx(&file, "wrong", NOW),
            Err(AppError::WrongKeePassPassword)
        ));
    }

    #[test]
    fn version_4_databases_open_with_their_password() {
        for argon2 in [true, false] {
            let file = kdbx4("correct horse", argon2);
            check(&from_kdbx(&file, "correct horse", NOW).unwrap());
            assert!(matches!(
                from_kdbx(&file, "wrong", NOW),
                Err(AppError::WrongKeePassPassword)
            ));
        }
    }

    #[test]
    fn changed_databases_are_refused() {
        let mut file = kdbx4("pw", false);
        let last = file.len() - 40;
        file[last] ^= 1;
        assert!(from_kdbx(&file, "pw", NOW).is_err());
        let mut file = kdbx3("pw");
        let last = file.len() - 1;
        file[last] ^= 1;
        assert!(from_kdbx(&file, "pw", NOW).is_err());
        // Twofish isn't supported.
        let mut file = kdbx4("pw", false);
        file[15..31].copy_from_slice(&[
            0xad, 0x68, 0xf2, 0x9f, 0x57, 0x6f, 0x4b, 0xb9, 0xa3, 0x6a, 0xd4, 0x7a, 0xf9, 0x65,
            0x34, 0x6c,
        ]);
        assert!(from_kdbx(&file, "pw", NOW).is_err());
    }

    #[test]
    fn xml_exports_are_read_without_a_password() {
        let export = xml(&mut |v| v.to_owned());
        assert!(is_xml(export.as_bytes()));
        check(&from_xml(export.as_bytes(), None, NOW).unwrap());
    }

    #[test]
    fn version_4_times_are_seconds_since_the_year_1() {
        let seconds = (UNIX_EPOCH_SECONDS + 86_400) as u64;
        assert_eq!(time_ms(&encode64(&seconds.to_le_bytes())), Some(86_400_000));
        assert_eq!(
            base64("aGk=").as_deref().map(Vec::as_slice),
            Some(&b"hi"[..])
        );
    }
}

/// Databases made by pykeepass, a separate implementation (see
/// `tests/data/keepass/README.md`).
#[cfg(test)]
mod made_elsewhere {
    use super::*;

    const PASSWORD: &str = "correct horse battery";
    const NOW: u64 = 1_798_761_600_000;

    fn check(file: &[u8], name: &str) {
        let parsed = from_kdbx(file, PASSWORD, NOW).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(parsed.items.len(), 3, "{name}");
        assert_eq!(parsed.preview.skipped, 1, "{name}: the recycle bin's entry");
        let find = |title: &str| {
            parsed
                .items
                .iter()
                .find(|i| {
                    i.fields
                        .iter()
                        .any(|f| f.kind == FieldKind::Title && f.value.as_str() == title)
                })
                .unwrap_or_else(|| panic!("{name}: no {title}"))
        };
        let get = |item: &vault_core::Item, k: FieldKind| {
            item.fields
                .iter()
                .find(|f| f.kind == k)
                .map(|f| f.value.to_string())
        };

        let bank = find("HDFC & Co");
        assert_eq!(
            get(bank, FieldKind::Username).as_deref(),
            Some("arivera"),
            "{name}"
        );
        assert_eq!(
            get(bank, FieldKind::Password).as_deref(),
            Some("new-password-2"),
            "{name}"
        );
        assert_eq!(
            get(bank, FieldKind::Url).as_deref(),
            Some("https://netbanking.hdfcbank.com")
        );
        assert_eq!(
            get(bank, FieldKind::Notes).as_deref(),
            Some("line one\nline two")
        );
        assert!(get(bank, FieldKind::TotpSecret).is_some_and(|t| t.contains("JBSWY3DPEHPK3PXP")));
        let pin = bank.fields.iter().find(|f| f.label == "PIN").expect("PIN");
        assert_eq!(
            (pin.value.as_str(), pin.kind),
            ("4321", FieldKind::CustomConcealed),
            "{name}"
        );
        let branch = bank
            .fields
            .iter()
            .find(|f| f.label == "Branch")
            .expect("Branch");
        assert_eq!(
            (branch.value.as_str(), branch.kind),
            ("Koramangala", FieldKind::CustomText)
        );
        assert_eq!(bank.tags(), vec!["money", "india", "Banking"], "{name}");
        assert_eq!(bank.expires(), Some("2027-03-01"), "{name}");
        let history = bank.password_history();
        assert_eq!(history.len(), 1, "{name}");
        assert_eq!(history[0].1, "old-password-1", "{name}");

        let visa = find("Visa");
        assert_eq!(visa.tags(), vec!["Banking/Cards"], "{name}");
        assert_eq!(get(visa, FieldKind::Password).as_deref(), Some("1234"));

        let wifi = find("Wi-Fi");
        assert_eq!(wifi.item_type, ItemType::SecureNote, "{name}");
        assert_eq!(
            get(wifi, FieldKind::Notes).as_deref(),
            Some("password: hunter2 — ünïcödé ✓")
        );

        assert!(matches!(
            from_kdbx(file, "correct horse", NOW),
            Err(AppError::WrongKeePassPassword)
        ));
    }

    #[test]
    fn version_4_argon2d_aes() {
        check(
            include_bytes!("../tests/data/keepass/v4-argon2d-aes.kdbx"),
            "v4 Argon2d AES",
        );
    }

    #[test]
    fn version_4_argon2id_chacha20() {
        check(
            include_bytes!("../tests/data/keepass/v4-argon2id-chacha20.kdbx"),
            "v4 Argon2id ChaCha20",
        );
    }

    #[test]
    fn version_4_aes_kdf() {
        check(
            include_bytes!("../tests/data/keepass/v4-aeskdf-aes.kdbx"),
            "v4 AES-KDF",
        );
    }

    #[test]
    fn version_3_1() {
        check(
            include_bytes!("../tests/data/keepass/v3.1-aeskdf-aes.kdbx"),
            "v3.1",
        );
    }
}
