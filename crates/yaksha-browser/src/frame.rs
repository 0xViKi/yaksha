//! Messages with their length in front, as browsers send them to other programs.

use std::io::{self, ErrorKind, Read, Write};

use zeroize::Zeroizing;

/// The largest message in bytes, in both directions.
pub const LIMIT: usize = 64 * 1024;
/// The largest question, which is one with the picture of a QR code.
pub const PICTURE_LIMIT: usize = 512 * 1024;

/// Reads one message. `None` means that the other side is done.
pub fn read_frame(from: &mut impl Read) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    read(from, LIMIT)
}

/// Reads one question from a browser. Only one with a picture may be longer than `LIMIT`, which
/// `parse_request` checks.
pub fn read_question(from: &mut impl Read) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    read(from, PICTURE_LIMIT)
}

fn read(from: &mut impl Read, limit: usize) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let mut length = [0; 4];
    // Ending between two messages is fine, and inside one it is not.
    loop {
        match from.read(&mut length[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    from.read_exact(&mut length[1..])?;
    // Browsers use the order of the computer, which is this one wherever Yaksha runs.
    let length = u32::from_le_bytes(length) as usize;
    if length > limit {
        return Err(io::Error::new(ErrorKind::InvalidData, "the message is too long"));
    }
    let mut message = Zeroizing::new(vec![0; length]);
    from.read_exact(&mut message)?;
    Ok(Some(message))
}

pub fn write_frame(to: &mut impl Write, message: &[u8]) -> io::Result<()> {
    if message.len() > PICTURE_LIMIT {
        return Err(io::Error::new(ErrorKind::InvalidData, "the message is too long"));
    }
    // In one piece, so that a message is never half written when the program ends.
    let mut whole = Zeroizing::new(Vec::with_capacity(4 + message.len()));
    whole.extend_from_slice(&(message.len() as u32).to_le_bytes());
    whole.extend_from_slice(message);
    to.write_all(&whole)?;
    to.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"{}").unwrap();
        write_frame(&mut wire, b"").unwrap();
        write_frame(&mut wire, &vec![b'x'; LIMIT]).unwrap();
        let mut wire = wire.as_slice();
        assert_eq!(**read_frame(&mut wire).unwrap().unwrap(), *b"{}");
        assert_eq!(**read_frame(&mut wire).unwrap().unwrap(), *b"");
        assert_eq!(read_frame(&mut wire).unwrap().unwrap().len(), LIMIT);
        assert!(read_frame(&mut wire).unwrap().is_none());
    }

    #[test]
    fn what_is_too_long_or_cut_off() {
        assert!(write_frame(&mut Vec::new(), &vec![0; PICTURE_LIMIT + 1]).is_err());
        for bad in [
            &(LIMIT as u32 + 1).to_le_bytes()[..],
            &u32::MAX.to_le_bytes(),
            &[1, 0],
            &[5, 0, 0, 0, b'{'],
        ] {
            assert!(read_frame(&mut &*bad).is_err(), "{bad:?}");
        }
        let mut wire = Vec::new();
        write_frame(&mut wire, &vec![b'x'; PICTURE_LIMIT]).unwrap();
        assert!(read_frame(&mut wire.as_slice()).is_err());
        assert!(read_question(&mut wire.as_slice()).unwrap().is_some());
    }
}
