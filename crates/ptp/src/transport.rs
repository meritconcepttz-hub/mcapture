//! How commands reach the camera. Wi-Fi (PTP/IP) and USB carry the same PTP
//! transactions; the Nikon layer does not care which.

use std::future::Future;
use std::pin::Pin;

use crate::ptpip::{Progress, PtpIpClient, Response};
use crate::Error;

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Transport: Send + Sync {
    /// One PTP transaction: `data_out` goes to the camera, data coming back is in the response.
    fn exchange<'a>(&'a self, code: u16, params: &'a [u32], data_out: Option<&'a [u8]>, progress: Option<Progress<'a>>) -> BoxFut<'a, Result<Response, Error>>;
    fn shutdown(&self) -> BoxFut<'_, ()>;
}

impl Transport for PtpIpClient {
    fn exchange<'a>(&'a self, code: u16, params: &'a [u32], data_out: Option<&'a [u8]>, progress: Option<Progress<'a>>) -> BoxFut<'a, Result<Response, Error>> {
        Box::pin(self.transact_with(code, params, data_out, progress))
    }
    fn shutdown(&self) -> BoxFut<'_, ()> {
        Box::pin(PtpIpClient::shutdown(self))
    }
}
