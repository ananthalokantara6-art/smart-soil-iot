use soil_contracts::ContractError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum SoilError {
    #[error("dataset kosong: tidak ada pembacaan valid")]
    EmptyDataset,

    #[error("nilai fisik di luar batas wajar: {0}")]
    InvalidPhysicalRange(String),

    #[error("perhitungan gagal: {0}")]
    ComputationError(String),

    #[error("gagal membaca sumber data: {0}")]
    DataSourceError(String),
}

impl From<SoilError> for ContractError {
    fn from(err: SoilError) -> Self {
        match err {
            SoilError::DataSourceError(msg) => ContractError::Storage(msg),
            other => ContractError::Validation(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, SoilError>;
