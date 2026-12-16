//! Décodeur matériel de macOS (étape 2) : `VTDecompressionSession`, sortie en `IOSurface`
//! affichée sans copie par Metal.

use super::{DecodeError, DecodedFrame, Decoder};
use crate::reassembly::CompleteFrame;

#[derive(Default)]
pub struct VideoToolboxDecoder;

impl Decoder for VideoToolboxDecoder {
    fn decode(&mut self, _frame: &CompleteFrame) -> Result<DecodedFrame, DecodeError> {
        Err(DecodeError::NotImplemented)
    }
}
