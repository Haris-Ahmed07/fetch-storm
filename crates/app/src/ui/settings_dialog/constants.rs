//! Constants and user-facing texts of the settings dialog.

pub(super) const NO_FOLDER_TEXT: &str = "No download folder found";
pub(super) const KIB: u64 = 1024;
pub(super) const MIB: u64 = 1024 * KIB;
pub(super) const UNIT_KB: &str = "KB/s";
pub(super) const UNIT_MB: &str = "MB/s";
pub(super) const BROWSER_NONE_LABEL: &str = "None";
pub(super) const BROWSER_HELP: &str = "Lets private, members-only and age-restricted videos work. \
    The browser must be installed here, and you must be signed in to the site in it.";
pub(super) const REMOTE_NOTE: &str =
    "Use it only on a trusted Wi-Fi. The connection is not encrypted, \
    so anyone on that network who learns the PIN can control your downloads. \
    Nothing listens while it is off.";
pub(super) const REMOTE_PENDING: &str =
    "Save to start the phone remote. The address, QR code and PIN show here.";
pub(super) const SPEED_LIMIT_ERROR: &str =
    "Speed limit must be a whole number. Use 0 for no limit.";
