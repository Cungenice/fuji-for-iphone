use std::io::Cursor;
use wasm_bindgen::prelude::*;
use rawler::{dng::convert::{convert_raw_source, ConvertParams}, rawsource::RawSource};

#[wasm_bindgen]
pub fn convert_raw_to_dng(input: &[u8], filename: &str) -> Result<Vec<u8>, JsValue> {
    let source = RawSource::new_from_slice(input).with_path(filename);
    // Safari's WASM build traps while rendering the embedded JPEG preview for
    // some valid ARW files. Lightroom can render the RAW mosaic itself, so keep
    // the RAW data and thumbnail but omit the optional full-size preview.
    let params = ConvertParams { embedded: false, preview: false, ..Default::default() };
    let mut output = Cursor::new(Vec::new());
    convert_raw_source(&source, &mut output, filename, &params)
        .map_err(|err| JsValue::from_str(&format!("RAW to DNG conversion failed: {err}")))?;
    Ok(output.into_inner())
}
