//! Versioned instrument identity followed by an opaque instrument state payload.

use std::fmt;

const MAGIC: &[u8; 4] = b"INST";
const VERSION: u8 = 1;
pub const MAX_HEADER_BYTES: usize = MAGIC.len() + 2 + u8::MAX as usize;

#[derive(Debug, PartialEq, Eq)]
pub enum State<'a> {
    Bare(&'a [u8]),
    Wrapped(&'a str, &'a [u8]),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    Version(u8),
    IdLength,
    IdEncoding,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("Truncated instrument state header"),
            Self::Version(version) => {
                write!(f, "Unknown instrument state envelope version {version}")
            }
            Self::IdLength => f.write_str("Instrument state id must have 1–255 bytes"),
            Self::IdEncoding => f.write_str("Instrument state id is not UTF-8"),
        }
    }
}

impl std::error::Error for Error {}

pub fn wrap(id: &str, payload: &[u8]) -> Result<Vec<u8>, Error> {
    let len = u8::try_from(id.len())
        .ok()
        .filter(|&n| n != 0)
        .ok_or(Error::IdLength)?;
    let mut bytes = Vec::with_capacity(MAGIC.len() + 2 + id.len() + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&[VERSION, len]);
    bytes.extend_from_slice(id.as_bytes());
    bytes.extend_from_slice(payload);
    Ok(bytes)
}

pub fn unwrap(bytes: &[u8]) -> Result<State<'_>, Error> {
    let Some(header) = bytes.strip_prefix(MAGIC) else {
        return Ok(State::Bare(bytes));
    };
    let (&version, rest) = header.split_first().ok_or(Error::Truncated)?;
    if version != VERSION {
        return Err(Error::Version(version));
    }
    let (&len, rest) = rest.split_first().ok_or(Error::Truncated)?;
    if len == 0 {
        return Err(Error::IdLength);
    }
    let (id, payload) = rest.split_at_checked(len.into()).ok_or(Error::Truncated)?;
    let id = str::from_utf8(id).map_err(|_| Error::IdEncoding)?;
    Ok(State::Wrapped(id, payload))
}

#[cfg(test)]
mod tests;
