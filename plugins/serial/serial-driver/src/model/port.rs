//! Port identity and metadata.

use super::error::{PortError, Result};
use serde::{Deserialize, Serialize};

/// Transport a port is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortKind {
    /// USB serial adapter or USB CDC device.
    Usb,
    /// PCI or on board UART.
    Builtin,
    /// Bluetooth serial profile.
    Bluetooth,
    /// Kind could not be determined.
    Unknown,
}

/// USB descriptor fields of a port. They name the port and identify nothing:
/// two ports of one device carry the same vendor, product and serial number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbInfo {
    /// USB vendor id.
    pub vid: u16,
    /// USB product id.
    pub pid: u16,
    /// Device serial number, when the device reports one.
    pub serial_number: Option<String>,
    /// Manufacturer string.
    pub manufacturer: Option<String>,
    /// Product string.
    pub product: Option<String>,
    /// String of the interface the port is on (iInterface), when the device
    /// reports one: what tells apart two ports of one device.
    pub interface: Option<String>,
}

/// Which port a caller means: the path the kernel gave it.
///
/// A device that comes back is given its old number when nothing holds its
/// node, so the path is what a port is opened at again. It is an enum of
/// kinds, so a port that is not a device node is one more kind.
///
/// Its text form is what a configuration file carries — `path:/dev/…` — so
/// that is what it is written as and read back from, rather than a map of its
/// fields: a key is read by whoever opens the file, and a line of text is a
/// key nobody has to decode.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum PortId {
    /// Operating system path, e.g. `/dev/ttyACM1` or `COM3`.
    Path(String),
}

/// The word in front of the text form of a path.
const PATH_KIND: &str = "path";

/// One port found in the system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortInfo {
    /// Operating system path, e.g. `/dev/ttyUSB0` or `COM3`.
    pub path: String,
    /// Transport of the port.
    pub kind: PortKind,
    /// USB descriptors when the port is a USB device.
    pub usb: Option<UsbInfo>,
    /// The current process may open the port for reading and writing.
    pub accessible: bool,
}

impl std::fmt::Display for PortId {
    /// The text form of the identity, which is what a configuration file
    /// carries and what [`FromStr::from_str`](std::str::FromStr::from_str) reads.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(path) => write!(formatter, "{PATH_KIND}:{path}"),
        }
    }
}

impl std::str::FromStr for PortId {
    type Err = PortError;

    /// Reads back what [`std::fmt::Display`] wrote.
    ///
    /// A path is the rest of the text, so a path with a colon in it comes back
    /// as it went in. A kind this version does not know is
    /// [`PortError::Kind`], apart from a text that is no key at all.
    fn from_str(text: &str) -> Result<Self> {
        let key = || PortError::Key {
            text: text.to_string(),
        };
        let (kind, rest) = text.split_once(':').ok_or_else(key)?;
        if kind.is_empty() || rest.is_empty() {
            return Err(key());
        }
        match kind {
            PATH_KIND => Ok(Self::Path(rest.to_string())),
            _ => Err(PortError::Kind {
                text: text.to_string(),
            }),
        }
    }
}

impl From<PortId> for String {
    fn from(id: PortId) -> Self {
        id.to_string()
    }
}

impl TryFrom<String> for PortId {
    type Error = PortError;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl PortInfo {
    /// Which port this is.
    pub fn id(&self) -> PortId {
        PortId::Path(self.path.clone())
    }

    /// Human readable label: path plus product string when available.
    pub fn label(&self) -> String {
        match self.usb.as_ref().and_then(|usb| usb.product.as_ref()) {
            Some(product) => format!("{} ({product})", self.path),
            None => self.path.clone(),
        }
    }

    /// Name the device resolved to: the string of its interface when the
    /// device reports one, else the manufacturer and the product, else the
    /// USB identifiers, and the transport for everything else.
    ///
    /// The string of the interface is not joined to the other two: it often
    /// carries the manufacturer already.
    pub fn resolved_name(&self) -> String {
        let Some(usb) = &self.usb else {
            return match self.kind {
                PortKind::Builtin => "UART".to_string(),
                PortKind::Bluetooth => "Bluetooth".to_string(),
                PortKind::Usb => "USB".to_string(),
                PortKind::Unknown => "TTY".to_string(),
            };
        };
        if let Some(interface) = usb.interface.as_deref().map(str::trim)
            && !interface.is_empty()
        {
            return interface.to_string();
        }
        match self.model() {
            Some(model) => model,
            None => format!("USB {:04x}:{:04x}", usb.vid, usb.pid),
        }
    }

    /// The manufacturer and the product of a USB device, when it reports
    /// either.
    pub fn model(&self) -> Option<String> {
        let usb = self.usb.as_ref()?;
        let parts: Vec<&str> = [&usb.manufacturer, &usb.product]
            .into_iter()
            .flatten()
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}
