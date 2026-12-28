//! What went wrong, in words that help.

use std::io::ErrorKind;

/// The error of Windows or the disk that is behind this one.
pub fn cause(error: &nyxara_core::error::Error) -> Option<&std::io::Error> {
    error.chain().find_map(|cause| cause.downcast_ref())
}

/// The error in words, with what helps against it if that is known.
pub fn explain(error: &nyxara_core::error::Error) -> String {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let help = cause(error).and_then(|io| match (io.raw_os_error(), io.kind()) {
        (Some(SHARING_VIOLATION | LOCK_VIOLATION), _) => Some("another program is using the file: close the game or whatever has it open, then try again"),
        (_, ErrorKind::PermissionDenied) => Some("Windows does not allow it: the file may be read-only, or the game or another program has it open"),
        (_, ErrorKind::StorageFull) => Some("the disk is full: a rebuilt archive takes as much space as the original, which is 28.5 GB for audio.rpf"),
        _ => None,
    });
    help.map_or_else(|| format!("{error:#}"), |help| format!("{error:#} ({help})"))
}

#[cfg(test)]
mod tests {
    use nyxara_core::explain::*;

    #[test]
    fn errors_come_with_help() {
        let said = |io: std::io::Error| explain(&nyxara_core::error::Error::from(io).context("writing x.rpf"));
        assert!(said(ErrorKind::StorageFull.into()).contains("28.5 GB"));
        assert!(said(ErrorKind::PermissionDenied.into()).ends_with("has it open)"));
        assert!(said(ErrorKind::InvalidData.into()).starts_with("writing x.rpf: "));
        assert!(!said(ErrorKind::InvalidData.into()).contains('('));
        #[cfg(windows)]
        assert!(said(std::io::Error::from_raw_os_error(32)).contains("close the game"));
    }
}
