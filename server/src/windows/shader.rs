//! Compute shaders, compiled when the stream opens, and their constants.

use std::mem;

use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile,
};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_USAGE_DEFAULT, ID3D11Buffer, ID3D11ComputeShader, ID3D11Device,
};
use windows::core::{PCSTR, s};

use super::d3d::capture_error;
use crate::media::MediaError;

pub struct Source {
    /// Named in the compilation errors.
    pub file: PCSTR,
    pub code: &'static str,
}

pub fn empty(call: &str) -> MediaError {
    MediaError::Capture(format!("{call}: no object returned"))
}

pub fn compile(device: &ID3D11Device, source: &Source, entry: PCSTR) -> Result<ID3D11ComputeShader, MediaError> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: `source` is read during the call; the output blobs live after it.
    let compiled = unsafe {
        D3DCompile(
            source.code.as_ptr().cast(),
            source.code.len(),
            source.file,
            None,
            None,
            entry,
            s!("cs_5_0"),
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_ENABLE_STRICTNESS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = compiled {
        let detail = errors.as_ref().map(blob_bytes).map(String::from_utf8_lossy).unwrap_or_default();
        return Err(MediaError::Capture(format!("shader compilation: {error} {detail}")));
    }
    let code = code.ok_or_else(|| empty("D3DCompile"))?;
    let mut shader = None;
    // SAFETY: `code` is the cs_5_0 binary D3DCompile just produced.
    unsafe { device.CreateComputeShader(blob_bytes(&code), None, Some(&mut shader)) }
        .map_err(capture_error("CreateComputeShader"))?;
    shader.ok_or_else(|| empty("CreateComputeShader"))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob keeps `GetBufferSize` bytes at `GetBufferPointer` while it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

/// A buffer for the shader's `cbuffer`, which `T` matches field by field.
pub fn constant_buffer<T>(device: &ID3D11Device) -> Result<ID3D11Buffer, MediaError> {
    const { assert!(mem::size_of::<T>().is_multiple_of(16)) };
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: mem::size_of::<T>() as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    create_buffer(device, &desc)
}

pub fn create_buffer(device: &ID3D11Device, desc: &D3D11_BUFFER_DESC) -> Result<ID3D11Buffer, MediaError> {
    let mut buffer = None;
    // SAFETY: `desc` lives during the call; output into `buffer`.
    unsafe { device.CreateBuffer(desc, None, Some(&mut buffer)) }.map_err(capture_error("CreateBuffer"))?;
    buffer.ok_or_else(|| empty("CreateBuffer"))
}
