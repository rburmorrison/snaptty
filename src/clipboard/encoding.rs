use anyhow::Context as _;
use base64::Engine as _;

const BITMAPV5HEADER_SIZE_BYTES: u32 = 124;
const BI_RGB: u32 = 0;
const LCS_SRGB: u32 = 0x7352_4742;
const LCS_GM_IMAGES: u32 = 4;

/// Encodes straight RGBA8 pixels into a Windows `CF_DIBV5` (`BITMAPV5HEADER` + bottom-up BGRA)
/// byte buffer.
///
/// # Errors
///
/// Returns an error if dimensions are non-positive, exceed `i32::MAX`, overflow `u32` byte sizing,
/// or do not match `straight_rgba_bytes.len()`.
pub fn encode_dibv5(
    width_pixels: u32,
    height_pixels: u32,
    straight_rgba_bytes: &[u8],
) -> anyhow::Result<Vec<u8>> {
    if width_pixels == 0 || height_pixels == 0 {
        anyhow::bail!("Clipboard DIBV5 image dimensions must be positive");
    }

    let signed_width = i32::try_from(width_pixels)
        .with_context(|| format!("Image width {width_pixels}px exceeds Win32 i32 limit"))?;
    let signed_height = i32::try_from(height_pixels)
        .with_context(|| format!("Image height {height_pixels}px exceeds Win32 i32 limit"))?;

    let width_usize = usize::try_from(width_pixels).context("Image width exceeds usize")?;
    let height_usize = usize::try_from(height_pixels).context("Image height exceeds usize")?;
    let row_bytes = width_usize
        .checked_mul(4)
        .context("DIBV5 row byte stride overflowed")?;
    let expected_pixel_bytes = row_bytes
        .checked_mul(height_usize)
        .context("DIBV5 pixel buffer size overflowed")?;

    if straight_rgba_bytes.len() != expected_pixel_bytes {
        anyhow::bail!(
            "RGBA pixel buffer length ({}) does not match {}x{} ({expected_pixel_bytes} bytes)",
            straight_rgba_bytes.len(),
            width_pixels,
            height_pixels
        );
    }

    let image_size_bytes = u32::try_from(expected_pixel_bytes)
        .context("DIBV5 pixel buffer exceeds Win32 32-bit size limit")?;
    let header_size =
        usize::try_from(BITMAPV5HEADER_SIZE_BYTES).context("BITMAPV5HEADER size exceeds usize")?;
    let total_size = header_size
        .checked_add(expected_pixel_bytes)
        .context("DIBV5 total buffer size overflowed")?;

    let mut buffer = Vec::with_capacity(total_size);

    // Emit 124-byte BITMAPV5HEADER with BI_RGB (0) and positive height (bottom-up scanlines) to
    // avoid Windows' BI_BITFIELDS +12-byte offset shift in synthesized CF_DIB/CF_BITMAP formats.
    buffer.extend_from_slice(&BITMAPV5HEADER_SIZE_BYTES.to_le_bytes());
    buffer.extend_from_slice(&signed_width.to_le_bytes());
    buffer.extend_from_slice(&signed_height.to_le_bytes());
    buffer.extend_from_slice(&1_u16.to_le_bytes()); // bV5Planes
    buffer.extend_from_slice(&32_u16.to_le_bytes()); // bV5BitCount
    buffer.extend_from_slice(&BI_RGB.to_le_bytes()); // bV5Compression
    buffer.extend_from_slice(&image_size_bytes.to_le_bytes()); // bV5SizeImage
    buffer.extend_from_slice(&0_i32.to_le_bytes()); // bV5XPelsPerMeter
    buffer.extend_from_slice(&0_i32.to_le_bytes()); // bV5YPelsPerMeter
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5ClrUsed
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5ClrImportant
    buffer.extend_from_slice(&0x00FF_0000_u32.to_le_bytes()); // bV5RedMask
    buffer.extend_from_slice(&0x0000_FF00_u32.to_le_bytes()); // bV5GreenMask
    buffer.extend_from_slice(&0x0000_00FF_u32.to_le_bytes()); // bV5BlueMask
    buffer.extend_from_slice(&0xFF00_0000_u32.to_le_bytes()); // bV5AlphaMask
    buffer.extend_from_slice(&LCS_SRGB.to_le_bytes()); // bV5CSType
    buffer.extend_from_slice(&[0_u8; 36]); // bV5Endpoints (unused for LCS_sRGB)
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5GammaRed
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5GammaGreen
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5GammaBlue
    buffer.extend_from_slice(&LCS_GM_IMAGES.to_le_bytes()); // bV5Intent
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5ProfileData
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5ProfileSize
    buffer.extend_from_slice(&0_u32.to_le_bytes()); // bV5Reserved

    for row in straight_rgba_bytes.chunks_exact(row_bytes).rev() {
        for &[r, g, b, a] in row.as_chunks::<4>().0 {
            buffer.extend_from_slice(&[b, g, r, a]);
        }
    }

    Ok(buffer)
}

/// Encodes PNG bytes as standard RFC 4648 Base64 for piping to WSL PowerShell `stdin`.
#[must_use]
pub fn encode_png_base64(png_bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(png_bytes)
}

const WSL_POWERSHELL_SCRIPT: &str = include_str!("../../resources/scripts/wsl_copy.ps1");

/// Returns the PowerShell script that reads Base64 PNG from `$input` and writes both
/// `"PNG"` and `Bitmap` formats to the Windows clipboard.
#[must_use]
pub const fn wsl_powershell_script() -> &'static str {
    WSL_POWERSHELL_SCRIPT
}

/// Encodes a PowerShell script as UTF-16LE Base64 for PowerShell's `-EncodedCommand` flag.
#[must_use]
pub fn encode_powershell_encoded_command(script: &str) -> String {
    let utf16_le_bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16_le_bytes)
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;

    use super::{
        encode_dibv5, encode_png_base64, encode_powershell_encoded_command, wsl_powershell_script,
    };

    fn le_u32(slice: &[u8]) -> u32 {
        u32::from_le_bytes(slice.try_into().expect("4-byte u32"))
    }

    fn le_i32(slice: &[u8]) -> i32 {
        i32::from_le_bytes(slice.try_into().expect("4-byte i32"))
    }

    fn le_u16(slice: &[u8]) -> u16 {
        u16::from_le_bytes(slice.try_into().expect("2-byte u16"))
    }

    #[test]
    fn encode_dibv5_writes_valid_header_and_bottom_up_bgra_pixels() {
        // 2x2 straight RGBA image:
        // top row:    (10, 20, 30, 40), (50, 60, 70, 80)
        // bottom row: (90, 100, 110, 120), (130, 140, 150, 0)
        let rgba = [
            10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 0,
        ];

        let dib = encode_dibv5(2, 2, &rgba).expect("dibv5 encodes");
        assert_eq!(dib.len(), 124 + 16);

        assert_eq!(le_u32(&dib[0..4]), 124); // bV5Size
        assert_eq!(le_i32(&dib[4..8]), 2); // bV5Width
        assert_eq!(le_i32(&dib[8..12]), 2); // bV5Height (bottom-up)
        assert_eq!(le_u16(&dib[12..14]), 1); // bV5Planes
        assert_eq!(le_u16(&dib[14..16]), 32); // bV5BitCount
        assert_eq!(le_u32(&dib[16..20]), 0); // BI_RGB
        assert_eq!(le_u32(&dib[20..24]), 16); // bV5SizeImage
        assert_eq!(le_u32(&dib[40..44]), 0x00FF_0000); // Red mask
        assert_eq!(le_u32(&dib[44..48]), 0x0000_FF00); // Green mask
        assert_eq!(le_u32(&dib[48..52]), 0x0000_00FF); // Blue mask
        assert_eq!(le_u32(&dib[52..56]), 0xFF00_0000); // Alpha mask
        assert_eq!(le_u32(&dib[56..60]), 0x7352_4742); // LCS_sRGB
        assert_eq!(le_u32(&dib[108..112]), 4); // LCS_GM_IMAGES

        // Bottom row emitted first, converted from RGBA -> BGRA.
        assert_eq!(
            &dib[124..],
            &[
                110, 100, 90, 120, 150, 140, 130, 0, 30, 20, 10, 40, 70, 60, 50, 80,
            ]
        );
    }

    #[test]
    fn encode_dibv5_rejects_zero_dimensions_or_mismatched_buffer() {
        assert!(encode_dibv5(0, 1, &[]).is_err());
        assert!(encode_dibv5(1, 0, &[]).is_err());
        assert!(encode_dibv5(2, 2, &[0_u8; 12]).is_err());
        assert!(encode_dibv5(u32::MAX, 1, &[0_u8; 4]).is_err());
    }

    #[test]
    fn encode_png_base64_round_trips_and_wsl_script_encodes_as_utf16le_base64() {
        let sample = b"\x89PNG\r\n\x1a\nhello";
        let encoded = encode_png_base64(sample);
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("valid base64");
        assert_eq!(decoded, sample);

        let script = wsl_powershell_script();
        assert!(script.contains("(@($input) -join '').Trim()"));
        assert!(script.contains("New-Object System.IO.MemoryStream (,$bytes)"));
        assert!(script.contains("$data.SetData('PNG', $false, $pngStream)"));
        assert!(script.contains("$data.SetImage($bitmap)"));
        assert!(script.contains("SetDataObject($data, $true, 5, 50)"));

        let encoded_command = encode_powershell_encoded_command(script);
        assert!(!encoded_command.chars().any(char::is_whitespace));
        assert!(!encoded_command.contains('"'));

        let utf16_le_bytes = base64::engine::general_purpose::STANDARD
            .decode(&encoded_command)
            .expect("valid encoded command base64");
        let (chunks, remainder) = utf16_le_bytes.as_chunks::<2>();
        assert_eq!(remainder, [0_u8; 0]);
        let code_units: Vec<u16> = chunks.iter().copied().map(u16::from_le_bytes).collect();
        let round_tripped = String::from_utf16(&code_units).expect("valid UTF-16LE");
        assert_eq!(round_tripped, script);
    }
}
