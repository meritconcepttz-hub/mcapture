//! mCapture's camera layer: PTP datasets, PTP/IP transport and the Nikon
//! vendor extensions, plus a simulated Nikon camera for development.

pub mod codec;
pub mod nikon;
pub mod ptpip;
pub mod sim;
pub mod tiff;
pub mod transport;
pub mod types;
pub mod usb;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    #[error("unexpected data from the camera: {0}")]
    Malformed(String),
    /// Init_Fail. On recent Nikon bodies reason 1 means the camera's active
    /// network profile is paired with a different computer.
    #[error("the camera refused the connection (reason {0})")]
    InitFail(u32),
    #[error("{name} (0x{code:04x})")]
    Response { code: u16, name: &'static str },
    #[error("the camera is busy")]
    Busy,
    #[error("the camera did not answer in time")]
    Timeout,
    #[error("the camera disconnected")]
    Disconnected,
}

impl Error {
    pub fn code(&self) -> Option<u16> {
        match self {
            Error::Response { code, .. } => Some(*code),
            _ => None,
        }
    }

    /// The connection itself is gone (as opposed to one command failing).
    pub fn is_fatal(&self) -> bool {
        matches!(self, Error::Io(_) | Error::Disconnected | Error::Timeout | Error::Malformed(_))
    }
}
