#[cfg(test)]
pub(crate) mod tests;
#[cfg(windows)]
mod windows;

use crate::{Adapter, Error};
use std::{ffi::CString, num::NonZeroU32, str::FromStr};

#[derive(Debug, Clone)]
pub struct BindDevice {
    #[allow(unused)]
    index: NonZeroU32,
    #[allow(unused)]
    name: CString,
    #[cfg(windows)]
    pin: windows::AdapterPin,
}

impl BindDevice {
    #[cfg(not(windows))]
    pub fn new_from_name(name: &str) -> crate::Result<Self> {
        let name = CString::new(name).map_err(|_| Error::BindDeviceInvalid)?;

        let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
        let index = NonZeroU32::new(index)
            .ok_or_else(|| Error::BindDeviceInvalidError(std::io::Error::last_os_error()))?;
        Ok(Self { index, name })
    }

    #[cfg(windows)]
    pub fn new_from_name(name: &str) -> crate::Result<Self> {
        let adapters = crate::adapters()?;
        let adapter = adapters.iter().find(|adapter| adapter.name == name);
        Self::try_from(adapter.ok_or(Error::BindDeviceInvalid)?)
    }

    pub fn index(&self) -> NonZeroU32 {
        self.index
    }

    pub fn name(&self) -> &str {
        // We constructed from a string so this can't fail
        unsafe { std::str::from_utf8_unchecked(self.name.to_bytes()) }
    }

    #[cfg(target_os = "macos")]
    pub fn bind_sref(&self, sref: &socket2::Socket, is_v6: bool) -> crate::Result<()> {
        if is_v6 {
            sref.bind_device_by_index_v6(Some(self.index))
                .map_err(Error::BindDeviceSetDeviceError)
        } else {
            sref.bind_device_by_index_v4(Some(self.index))
                .map_err(Error::BindDeviceSetDeviceError)
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn bind_sref(&self, sref: &socket2::Socket, _is_v6: bool) -> crate::Result<()> {
        let name = self.name.as_bytes_with_nul();
        sref.bind_device(Some(name))
            .map_err(Error::BindDeviceSetDeviceError)
    }

    #[cfg(windows)]
    /// Everything that the socket sends leaves through the adapter or fails. A listening socket or
    /// one that receives UDP still takes packets from other adapters.
    pub fn bind_sref(&self, sref: &socket2::Socket, is_v6: bool) -> crate::Result<()> {
        self.pin
            .apply(sref, is_v6)
            .map_err(Error::BindDeviceSetDeviceError)
    }

    /// The address that an outgoing connection must be bound to.
    #[cfg(windows)]
    pub(crate) fn source_address(&self, is_v6: bool) -> crate::Result<std::net::IpAddr> {
        self.pin
            .source_address(is_v6)
            .ok_or(Error::BindDeviceNoAddress)
    }
}

impl TryFrom<&Adapter> for BindDevice {
    type Error = crate::Error;

    #[cfg(windows)]
    fn try_from(adapter: &Adapter) -> crate::Result<Self> {
        Ok(Self {
            index: adapter
                .index_v4
                .or(adapter.index_v6)
                .ok_or(Error::BindDeviceInvalid)?,
            name: CString::new(adapter.name.as_str()).map_err(|_| Error::BindDeviceInvalid)?,
            pin: windows::AdapterPin::new(adapter),
        })
    }

    #[cfg(not(windows))]
    fn try_from(_adapter: &Adapter) -> crate::Result<Self> {
        Err(Error::BindDeviceNotSupported)
    }
}

impl FromStr for BindDevice {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new_from_name(s)
    }
}
