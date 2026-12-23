pub mod registration;
pub mod system;
pub mod transfer;

pub(crate) fn digest(token: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub mod members;
