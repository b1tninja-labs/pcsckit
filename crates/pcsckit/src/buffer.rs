//! The two-call shape most of the listing functions share: ask for the length, then for the data.

use std::vec;
use std::vec::Vec;

use crate::Error;

/// Runs `call` with no buffer for the length needed, then with a buffer of that length. The data
/// may grow between the two, so a buffer found too short is asked for again, twice.
pub(crate) fn read_sized<T: Clone + Default>(
    mut call: impl FnMut(Option<&mut [T]>) -> Result<usize, u32>,
) -> Result<Vec<T>, Error> {
    let mut tries = 0;
    loop {
        let needed = call(None).map_err(Error)?;
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut data = vec![T::default(); needed];
        tries += 1;
        match call(Some(&mut data)).map_err(Error) {
            Ok(written) => {
                data.truncate(written);
                return Ok(data);
            }
            Err(Error::INSUFFICIENT_BUFFER) if tries < 3 => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::read_sized;
    use crate::Error;

    /// A service whose data is one octet longer at each call for the length.
    #[test]
    fn a_length_that_grew_is_asked_again_and_only_twice() {
        let mut length = 0;
        let mut grows = 1;
        let mut call = |grows: &mut u32, buffer: Option<&mut [u8]>| match buffer {
            None => {
                length += 1;
                Ok(length)
            }
            Some(buffer) if *grows > 0 => {
                *grows -= 1;
                let _ = buffer;
                Err(Error::INSUFFICIENT_BUFFER.0)
            }
            Some(buffer) => {
                buffer.fill(7);
                Ok(buffer.len() - 1)
            }
        };
        assert_eq!(read_sized(|b| call(&mut grows, b)), Ok(std::vec![7]));
        grows = 3;
        assert_eq!(
            read_sized(|b| call(&mut grows, b)),
            Err(Error::INSUFFICIENT_BUFFER)
        );
        assert_eq!(grows, 0);
    }

    #[test]
    fn nothing_to_read_is_not_asked_twice() {
        let mut calls = 0;
        let read = read_sized(|buffer: Option<&mut [u8]>| {
            calls += 1;
            assert!(buffer.is_none());
            Ok(0)
        });
        assert_eq!(read, Ok(std::vec![]));
        assert_eq!(calls, 1);
    }
}
