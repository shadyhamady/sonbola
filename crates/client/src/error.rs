use serde::{Serialize, Serializer};

#[derive(thiserror::Error, Debug)]
pub enum ClientError {
    /// The PC could not be reached (off, other network, firewall).
    #[error("تعذّر الاتصال بالحاسوب")]
    Network(String),
    /// The PC answered with an error (Arabic message from the server).
    #[error("{message}")]
    Api { status: u16, message: String, app_version: Option<String> },
    #[error("{0}")]
    Invalid(String),
    #[error("خطأ في قاعدة البيانات المحلية: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("بيانات غير صالحة: {0}")]
    Json(#[from] serde_json::Error),
}

impl ClientError {
    pub fn is_network(&self) -> bool {
        matches!(self, ClientError::Network(_))
    }
}

impl Serialize for ClientError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, ClientError>;
