//! FairPlay CBCS ('cbcs' scheme, ISO/IEC 23001-7) sample decryption.

use crate::fmp4::{Fragment, Init, Tenc};
use crate::{Error, Result};

/// Opens FairPlay keys and decrypts sample data in place.
///
/// Select a key with `(adam_id, skd_uri)`, then decrypt byte runs. `decrypt`
/// receives a run whose length is a multiple of 16 and decrypts it as one AES-CBC
/// chain starting from the key's IV (Apple Music ALAC uses a constant IV and
/// full-subsample encryption, crypt=1/skip=0 or crypt=0/skip=0).
pub trait SampleDecryptor {
    /// Select the key for following [`decrypt`](Self::decrypt) calls.
    /// `adam_id` is "0" for the shared prefetch key
    /// `skd://itunes.apple.com/P000000000/s1/e1`, otherwise the track's catalog id.
    fn open_key(&mut self, adam_id: &str, key_uri: &str) -> Result<()>;
    /// Decrypt `data` in place. `data.len()` is a non-zero multiple of 16.
    /// Returns [`crate::Error::StaleKey`] when the key must be reopened.
    fn decrypt(&mut self, data: &mut [u8]) -> Result<()>;
    /// Optional non-blocking hint to warm `(adam_id, key_uri)` in the background
    /// so segment 1 decrypts without stalling after segment 0 finishes.
    fn warm_key(&self, _adam_id: &str, _key_uri: &str) {}
}

/// Decrypt one sample in place:
/// skip_blocks == 0 → each protected range is truncated to a multiple of 16 and decrypted in ONE call;
/// pattern (crypt/skip) → gather the crypt blocks of a range into one buffer, ONE call, scatter back.
/// Ranges shorter than 16 bytes (or the crypt block length) are left as is.
pub fn decrypt_sample(
    dec: &mut dyn SampleDecryptor,
    tenc: &Tenc,
    sample: &mut [u8],
    subsamples: &[(u16, u32)],
) -> Result<()> {
    decrypt_sample_with_buffer(dec, tenc, sample, subsamples, &mut Vec::new())
}

fn decrypt_sample_with_buffer(
    dec: &mut dyn SampleDecryptor,
    tenc: &Tenc,
    sample: &mut [u8],
    subsamples: &[(u16, u32)],
    buffer: &mut Vec<u8>,
) -> Result<()> {
    let crypt = usize::from(tenc.crypt_blocks) * 16;
    let skip = usize::from(tenc.skip_blocks) * 16;
    if subsamples.is_empty() {
        return decrypt_range(dec, sample, crypt, skip, buffer);
    }
    let len = sample.len();
    let mut pos = 0usize;
    for (i, &(clear, protected)) in subsamples.iter().enumerate() {
        pos += usize::from(clear);
        if protected == 0 {
            continue;
        }
        let end = pos
            .checked_add(protected as usize)
            .filter(|&end| end <= len)
            .ok_or_else(|| {
                Error::Decrypt(format!(
                    "subsample {i} exceeds sample ({pos}+{protected} > {len})"
                ))
            })?;
        decrypt_range(dec, &mut sample[pos..end], crypt, skip, buffer)?;
        pos = end;
    }
    Ok(())
}

fn decrypt_range(
    dec: &mut dyn SampleDecryptor,
    data: &mut [u8],
    crypt: usize,
    skip: usize,
    buffer: &mut Vec<u8>,
) -> Result<()> {
    if skip == 0 {
        // Full-subsample encryption (Apple Music ALAC): the 0..15-byte tail is clear.
        let n = data.len() & !0xf;
        if n == 0 {
            return Ok(());
        }
        return dec.decrypt(&mut data[..n]);
    }
    if crypt == 0 || data.len() < crypt {
        return Ok(());
    }
    // The crypt blocks of one range form a single CBC chain.
    let step = crypt + skip;
    let groups = (data.len() - crypt) / step + 1;
    buffer.clear();
    buffer.reserve(groups * crypt);
    for group in data.chunks(step).take(groups) {
        buffer.extend_from_slice(&group[..crypt]);
    }
    dec.decrypt(buffer)?;
    for (group, block) in data.chunks_mut(step).zip(buffer.chunks_exact(crypt)) {
        group[..crypt].copy_from_slice(block);
    }
    Ok(())
}

/// Decrypt every sample of a fragment in place (bounds-checked; malformed subsample → Err).
/// Clear tracks are left untouched. On error `frag.data` is restored to the
/// original ciphertext, so the caller can reopen the key (e.g. after
/// [`Error::StaleKey`]) and decrypt the same fragment again.
pub fn decrypt_fragment(
    dec: &mut dyn SampleDecryptor,
    init: &Init,
    frag: &mut Fragment,
) -> Result<()> {
    let Some(tenc) = &init.tenc else {
        return Ok(());
    };
    let backup = frag.data.clone();
    let result = decrypt_samples(dec, tenc, frag);
    if result.is_err() {
        frag.data = backup;
    }
    result
}

fn decrypt_samples(dec: &mut dyn SampleDecryptor, tenc: &Tenc, frag: &mut Fragment) -> Result<()> {
    let len = frag.data.len();
    let mut buffer = Vec::new();
    for (i, s) in frag.samples.iter().enumerate() {
        let data = frag.data.get_mut(s.range.clone()).ok_or_else(|| {
            Error::Decrypt(format!(
                "sample {i} ({}..{}) outside fragment data ({len} bytes)",
                s.range.start, s.range.end
            ))
        })?;
        decrypt_sample_with_buffer(dec, tenc, data, &s.subsamples, &mut buffer)?;
    }
    Ok(())
}
