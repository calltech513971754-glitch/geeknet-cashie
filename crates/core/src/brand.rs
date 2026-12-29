//! Identity of the business that issues reports (master prompt §16). The dashboard design is not
//! touched by this; only reports use it. Logos are validated: PNG or JPEG only (no SVG: it can
//! carry scripts), checked by their magic bytes and header dimensions, at most 512 KB.

use crate::store::{Result, Store, StoreError};
use base64::Engine;
use serde::{Deserialize, Serialize};

pub const MAX_LOGO_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Branding {
    pub business_name: String,
    pub contact: Option<String>,
    pub address: Option<String>,
    pub business_id: Option<String>,
    pub color: String,
    pub header: Option<String>,
    pub footer: Option<String>,
    pub terms: Option<String>,
    pub language: String,
    /// USD | ILS | both
    pub currency_display: String,
}

impl Default for Branding {
    fn default() -> Self {
        Branding {
            business_name: "GeekNet".into(),
            contact: None,
            address: None,
            business_id: None,
            color: "#7c4dff".into(),
            header: None,
            footer: Some("GeekNet — Network of Things".into()),
            terms: None,
            language: "he".into(),
            currency_display: "both".into(),
        }
    }
}

fn clean(s: Option<&str>, max: usize) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect())
}

pub fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Returns (mime, width, height) for a PNG/JPEG, or an error.
pub fn sniff_image(bytes: &[u8]) -> Result<(&'static str, u32, u32)> {
    if bytes.len() > MAX_LOGO_BYTES {
        return Err(StoreError::Invalid(format!("logo too large (max {} KB)", MAX_LOGO_BYTES / 1024)));
    }
    if bytes.len() > 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        return dims("image/png", w, h);
    }
    if bytes.len() > 4 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        // walk JPEG segments to the first SOFn marker
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                break;
            }
            let marker = bytes[i + 1];
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return dims("image/jpeg", w, h);
            }
            if len < 2 {
                break;
            }
            i += 2 + len;
        }
        return Err(StoreError::Invalid("JPEG without a readable size".into()));
    }
    Err(StoreError::Invalid("logo must be a PNG or JPEG image".into()))
}

fn dims(m: &'static str, w: u32, h: u32) -> Result<(&'static str, u32, u32)> {
    if w == 0 || h == 0 || w > 4000 || h > 4000 {
        return Err(StoreError::Invalid(format!("logo size {w}×{h} is not allowed (1–4000 px)")));
    }
    Ok((m, w, h))
}

/// Accepts only `data:image/png;base64,...` / `data:image/jpeg;base64,...` whose bytes really are that.
pub fn validate_logo_data_url(d: &str) -> Result<(&'static str, u32, u32)> {
    let (head, b64) = d.split_once(',').ok_or_else(|| StoreError::Invalid("bad logo data".into()))?;
    let declared = match head {
        "data:image/png;base64" => "image/png",
        "data:image/jpeg;base64" | "data:image/jpg;base64" => "image/jpeg",
        _ => return Err(StoreError::Invalid("logo must be a PNG or JPEG image".into())),
    };
    if b64.len() > MAX_LOGO_BYTES * 4 / 3 + 8 {
        return Err(StoreError::Invalid(format!("logo too large (max {} KB)", MAX_LOGO_BYTES / 1024)));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| StoreError::Invalid("bad logo data".into()))?;
    let r = sniff_image(&bytes)?;
    if r.0 != declared {
        return Err(StoreError::Invalid("logo type does not match its content".into()));
    }
    Ok(r)
}

/// The same picture without anything that is not the picture: no place, camera, author, comment, thumbnail or bytes after
/// its end. The pixels are not touched. Unknown parts of the file are left out, not passed on.
pub fn plain_picture(d: &str) -> Result<String> {
    let (mime, ..) = validate_logo_data_url(d)?;
    let b64 = &base64::engine::general_purpose::STANDARD;
    let bytes = b64.decode(d.split_once(',').map_or("", |x| x.1).trim()).map_err(|_| StoreError::Invalid("bad logo data".into()))?;
    let plain = if mime == "image/png" { plain_png(&bytes) } else { plain_jpeg(&bytes) };
    Ok(format!("data:{mime};base64,{}", b64.encode(plain)))
}

fn plain_png(b: &[u8]) -> Vec<u8> {
    let mut out = b[..8].to_vec();
    let mut i = 8;
    while let Some(head) = b.get(i..i + 8) {
        let end = i + 12 + u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
        let Some(chunk) = b.get(i..end) else { break };
        if matches!(&head[4..], b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND" | b"gAMA" | b"cHRM" | b"sRGB" | b"sBIT") {
            out.extend_from_slice(chunk);
        }
        if &head[4..] == b"IEND" {
            break;
        }
        i = end;
    }
    out
}

fn plain_jpeg(b: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    let mut i = 2;
    while let Some(&[0xFF, marker]) = b.get(i..i + 2) {
        match marker {
            0xFF => i += 1, // filling
            0xD9 => break,
            0x01 | 0xD0..=0xD7 => i += 2,
            _ => {
                let Some(len) = b.get(i + 2..i + 4).map(|l| usize::from(u16::from_be_bytes([l[0], l[1]]))) else { break };
                let Some(part) = b.get(i..i + 2 + len).filter(|_| len >= 2) else { break };
                // APP14 says how the colours are stored; the other APPn and the comment are not the picture
                if !matches!(marker, 0xE0..=0xED | 0xEF | 0xFE) {
                    out.extend_from_slice(part);
                }
                i += 2 + len;
                if marker == 0xDA {
                    let data = b[i..].windows(2).position(|w| w[0] == 0xFF && !matches!(w[1], 0x00 | 0xD0..=0xD7)).unwrap_or(b.len() - i);
                    out.extend_from_slice(&b[i..i + data]);
                    i += data;
                }
            }
        }
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

impl Store {
    pub fn branding(&self) -> Result<Branding> {
        Ok(self.get_setting("branding")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    pub fn set_branding(&self, b: &Branding, actor: &str) -> Result<()> {
        let name = clean(Some(&b.business_name), 120).ok_or_else(|| StoreError::Invalid("business name required".into()))?;
        if !valid_color(&b.color) {
            return Err(StoreError::Invalid("colour must look like #7c4dff".into()));
        }
        let lang = if ["he", "en", "ar"].contains(&b.language.as_str()) { b.language.clone() } else { "he".into() };
        let cur = if ["USD", "ILS", "both"].contains(&b.currency_display.as_str()) { b.currency_display.clone() } else { "both".into() };
        let v = Branding {
            business_name: name,
            contact: clean(b.contact.as_deref(), 300),
            address: clean(b.address.as_deref(), 300),
            business_id: clean(b.business_id.as_deref(), 60),
            color: b.color.to_lowercase(),
            header: clean(b.header.as_deref(), 300),
            footer: clean(b.footer.as_deref(), 300),
            terms: clean(b.terms.as_deref(), 3000),
            language: lang,
            currency_display: cur,
        };
        self.set_setting("branding", &serde_json::to_string(&v)?)?;
        self.audit(actor, "branding_update", "reports", "ok", None)
    }

    /// None = use the built-in GeekNet logo.
    pub fn brand_logo(&self) -> Result<Option<String>> {
        self.get_setting("branding_logo")
    }

    pub fn set_brand_logo(&self, data_url: Option<&str>, actor: &str) -> Result<()> {
        match data_url {
            Some(d) => {
                validate_logo_data_url(d)?;
                self.set_setting("branding_logo", d)?;
            }
            None => {
                self.conn.execute("DELETE FROM settings WHERE key='branding_logo'", [])?;
            }
        }
        self.forget_logo_place(crate::logoplace::BUSINESS)?;
        self.audit(actor, "branding_logo", "reports", "ok", None)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32).to_be_bytes()[..], kind, body, b"crc."].concat()
    }

    /// A PNG with every needed part. Its data is `fill`, not real pixels.
    pub(crate) fn whole_png(w: u32, h: u32, fill: u8) -> Vec<u8> {
        let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
        [&b"\x89PNG\r\n\x1a\n"[..], &chunk(b"IHDR", &head), &chunk(b"IDAT", &[fill; 20]), &chunk(b"IEND", b"")].concat()
    }

    #[test]
    fn a_picture_leaves_without_what_the_camera_and_the_program_wrote_into_it() {
        let clean = |m: &str, b: &[u8]| {
            let d = plain_picture(&data(m, b)).unwrap();
            base64::engine::general_purpose::STANDARD.decode(d.split_once(',').unwrap().1).unwrap()
        };
        let png = whole_png(20, 10, 7);
        assert_eq!(clean("image/png", &png), png);
        let mut noisy = png[..33].to_vec();
        for k in [b"eXIf", b"tEXt", b"iTXt", b"zTXt", b"tIME", b"iCCP", b"prVt"] {
            noisy.extend(chunk(k, b"SECRET place"));
        }
        noisy.extend_from_slice(&png[33..]);
        noisy.extend_from_slice(b"SECRET after the end");
        assert_eq!(clean("image/png", &noisy), png);

        let part = |m: u8, body: &[u8]| [&[0xFF, m][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat();
        let (sof, scan) = (part(0xC0, &[8, 0, 50, 0, 100, 3, 0, 0, 0]), [&part(0xDA, &[1, 2, 3])[..], &[9, 0xFF, 0x00, 8, 0xFF, 0xD3, 7]].concat());
        let (dqt, adobe) = (part(0xDB, &[5; 9]), part(0xEE, b"Adobe12345"));
        let jpeg = [&[0xFF, 0xD8][..], &adobe, &dqt, &sof, &scan, &dqt, &scan, &[0xFF, 0xD9]].concat();
        assert_eq!(clean("image/jpeg", &jpeg), jpeg);
        let noisy = [&[0xFF, 0xD8][..], &part(0xE0, b"JFIF SECRET thumbnail"), &part(0xE1, b"Exif\0\0SECRET place"), &part(0xE2, b"SECRET"), &adobe, &part(0xFE, b"SECRET"), &dqt, &sof, &scan, &part(0xFE, b"SECRET"), &dqt, &scan, &[0xFF, 0xD9], b"SECRET second picture"].concat();
        assert_eq!(clean("image/jpeg", &noisy), jpeg);
        assert!(plain_picture("data:image/svg+xml;base64,AA==").is_err());
        // a file that is cut off in the middle gives what is there, and never more
        assert!(!clean("image/png", &noisy_cut(&png)).windows(6).any(|w| w == b"SECRET"));
    }

    fn noisy_cut(png: &[u8]) -> Vec<u8> {
        [&png[..33], &[0, 0, 200, 0][..], b"tEXtSECRET"].concat()
    }

    pub(crate) fn data(mime: &str, b: &[u8]) -> String {
        format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
    }

    #[test]
    fn logo_validation_rejects_bad_files() {
        assert!(validate_logo_data_url(&data("image/png", &png(200, 80))).is_ok());
        assert!(validate_logo_data_url(&data("image/svg+xml", b"<svg onload=alert(1)>")).is_err());
        assert!(validate_logo_data_url(&data("image/png", b"<script>alert(1)</script>")).is_err());
        assert!(validate_logo_data_url(&data("image/jpeg", &png(10, 10))).is_err(), "type mismatch");
        assert!(validate_logo_data_url(&data("image/png", &png(0, 10))).is_err());
        assert!(validate_logo_data_url(&data("image/png", &png(9000, 10))).is_err());
        let mut big = png(10, 10);
        big.resize(MAX_LOGO_BYTES + 10, 0);
        assert!(validate_logo_data_url(&data("image/png", &big)).is_err());
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0, 50, 0, 100, 3, 0, 0, 0, 0];
        assert_eq!(validate_logo_data_url(&data("image/jpeg", &jpeg)).unwrap(), ("image/jpeg", 100, 50));
    }

    #[test]
    fn branding_defaults_to_geeknet_and_validates() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.branding().unwrap().business_name, "GeekNet");
        assert!(s.brand_logo().unwrap().is_none());
        let mut b = Branding { business_name: "Studio X".into(), color: "#112233".into(), ..Default::default() };
        s.set_branding(&b, "owner").unwrap();
        assert_eq!(s.branding().unwrap().business_name, "Studio X");
        b.color = "red;}</style><script>".into();
        assert!(s.set_branding(&b, "owner").is_err());
        assert!(s.set_brand_logo(Some("data:text/html;base64,PHNjcmlwdD4="), "owner").is_err());
    }
}
