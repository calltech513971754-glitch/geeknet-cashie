//! Where a logo stands in the head of a report, and how much of it is seen: crop, size, place, turn and zoom.
//!
//! The picture he uploaded is never changed. The placement is kept next to it (settings `logo_place:*`) and becomes plain
//! CSS, so the preview and the printed file look the same. A report holds only the pixels that are seen: a picture that
//! was cut comes from the screen as a new picture ([`LogoCuts`]), checked here by [`LogoPlacement::for_report`], and
//! what a camera or a program wrote into the file is left out (`brand::plain_picture`). The head is a strip of
//! `HEAD_W` x `HEAD_H` mm. The business logo is measured from the right edge and the customer's from the left one, so the
//! same numbers fit a wider (landscape) page. `src/logoMath.ts` holds the same arithmetic for the editor; both are
//! tested against `tests/fixtures/logo_cases.json`.

use crate::report::esc;
use crate::store::{Result, Store, StoreError};
use base64::Engine;
use serde::{Deserialize, Serialize};

const DEFAULT_LOGO: &[u8] = include_bytes!("../../../apps/desktop/src/assets/geeknet-logo.png");

/// The strip of the logos, in mm: the width between the margins of an A4 page, and its height.
pub const HEAD_W: f64 = 178.0;
pub const HEAD_H: f64 = 26.0;
/// The business name stands in the middle of the strip, this wide.
pub const NAME_W: f64 = 58.0;
/// The box a logo fills when nobody edited it.
const AUTO_W: f64 = 52.0;
const AUTO_H: f64 = 20.0;
const MIN_W: f64 = 5.0;

/// The part of the picture that is seen, as fractions of the whole picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LogoPlacement {
    #[serde(default)]
    pub crop: Crop,
    /// Width of the frame before the turn, mm. Its height follows the shape of the crop.
    pub width: f64,
    /// Centre of the logo: mm from its own side of the page, and mm from the top of the strip.
    pub x: f64,
    pub y: f64,
    /// Degrees, clockwise.
    #[serde(default)]
    pub rotation: f64,
    /// Size of the picture inside the frame. 1 = the crop fills it.
    #[serde(default = "one")]
    pub zoom: f64,
}

fn one() -> f64 {
    1.0
}

/// The two logos of a report. None = as saved, or the automatic place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LogoPair {
    #[serde(default)]
    pub business: Option<LogoPlacement>,
    #[serde(default)]
    pub client: Option<LogoPlacement>,
}

/// The logos with only the part that is seen, made by the screen for one report. None = nothing was cut.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LogoCuts {
    #[serde(default)]
    pub business: Option<String>,
    #[serde(default)]
    pub client: Option<String>,
}

fn within(v: f64, lo: f64, hi: f64, other: f64) -> f64 {
    if v.is_finite() {
        v.max(lo).min(hi.max(lo))
    } else {
        other
    }
}

fn round(v: f64, k: f64) -> f64 {
    (v * k).round() / k
}

impl LogoPlacement {
    /// The place of a picture nobody edited: whole, at the side of the page, centred in height.
    pub fn auto(img: (u32, u32)) -> Self {
        let (w, h) = (f64::from(img.0), f64::from(img.1));
        let width = AUTO_W.min(AUTO_H * w / h);
        LogoPlacement { crop: Crop::default(), width, x: width / 2.0, y: HEAD_H / 2.0, rotation: 0.0, zoom: 1.0 }.fit(img)
    }

    /// Width and height of the frame before the turn, mm.
    pub fn frame(&self, img: (u32, u32)) -> (f64, f64) {
        (self.width, self.width * (self.crop.h * f64::from(img.1)) / (self.crop.w * f64::from(img.0)))
    }

    /// Width and height of the box around the turned frame, mm.
    pub fn bounds(&self, img: (u32, u32)) -> (f64, f64) {
        let (w, h) = self.frame(img);
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs())
    }

    /// Every number inside its limits and the whole logo inside the strip, so it can never cover what is under it.
    pub fn fit(self, img: (u32, u32)) -> Self {
        let mut p = self;
        p.crop.w = round(within(p.crop.w, 0.05, 1.0, 1.0), 1e4);
        p.crop.h = round(within(p.crop.h, 0.05, 1.0, 1.0), 1e4);
        p.crop.x = round(within(p.crop.x, 0.0, 1.0 - p.crop.w, 0.0), 1e4);
        p.crop.y = round(within(p.crop.y, 0.0, 1.0 - p.crop.h, 0.0), 1e4);
        p.zoom = round(within(p.zoom, 0.25, 4.0, 1.0), 1e2);
        p.rotation = match p.rotation {
            r if !r.is_finite() => 0.0,
            r if r.abs() > 180.0 => round(r - 360.0 * (r / 360.0).round(), 1e1),
            r => round(r, 1e1),
        };
        p.width = within(p.width, MIN_W, HEAD_W, AUTO_W);
        let (bw, bh) = p.bounds(img);
        let scale = (HEAD_W / bw).min(HEAD_H / bh);
        // made smaller: rounded down and finely, because a very tall picture turns 0.01 mm of width into a whole mm
        p.width = if scale < 1.0 { ((p.width * scale * 1e4 + 1e-6).floor() / 1e4).max(1e-4) } else { round(p.width, 1e4) };
        let (bw, bh) = p.bounds(img);
        p.x = round(within(p.x, bw / 2.0, HEAD_W - bw / 2.0, bw / 2.0), 1e4);
        p.y = round(within(p.y, bh / 2.0, HEAD_H - bh / 2.0, HEAD_H / 2.0), 1e4);
        p
    }

    /// The whole pixels of the picture that are seen: x, y, width, height. A pixel that is seen in part is left out.
    pub fn seen(&self, img: (u32, u32)) -> (u32, u32, u32, u32) {
        let zoom = self.zoom.max(1.0);
        let side = |from: f64, size: f64, px: u32| {
            let (s, all) = (size / zoom, f64::from(px));
            let a = ((from + (size - s) / 2.0) * all - 1e-6).ceil().min(all - 1.0).max(0.0);
            let b = ((from + (size + s) / 2.0) * all + 1e-6).floor().min(all);
            (a as u32, (b - a).max(1.0) as u32)
        };
        let ((x, w), (y, h)) = (side(self.crop.x, self.crop.w, img.0), side(self.crop.y, self.crop.h, img.1));
        (x, y, w, h)
    }

    /// The picture and its place as a report keeps them. `cut` = the part that is seen, needed only when there is more
    /// in the picture than that. Without it there is no report: hidden parts never go out quietly.
    pub fn for_report(self, data_url: &str, img: (u32, u32), cut: Option<&str>) -> Result<(String, LogoPlacement)> {
        let (x, y, w, h) = self.seen(img);
        if (x, y, w, h) == (0, 0, img.0, img.1) {
            return Ok((crate::brand::plain_picture(data_url)?, self));
        }
        let missing = || StoreError::Invalid("הלוגו החתוך לא הוכן, ולכן הדוח לא נוצר. פותחים את עריכת הלוגואים, שומרים ומנסים שוב.".into());
        let cut = crate::brand::plain_picture(cut.ok_or_else(missing)?)?;
        let (_, cw, ch) = crate::brand::validate_logo_data_url(&cut)?;
        // the same shape, and made smaller at most: a cut of another place or another picture is refused
        if cw > w || ch > h || (f64::from(h) * f64::from(cw) / f64::from(w) - f64::from(ch)).abs() > 1.0 {
            return Err(missing());
        }
        Ok((cut, LogoPlacement { crop: Crop::default(), zoom: self.zoom.min(1.0), ..self }.fit((cw, ch))))
    }

    /// The logo in the strip. `side`: the edge that `x` is measured from ("right" or "left").
    pub fn html(&self, src: &str, alt: &str, img: (u32, u32), side: &str) -> String {
        let (w, h) = self.frame(img);
        let c = &self.crop;
        let iw = w / c.w * self.zoom;
        let ih = iw * f64::from(img.1) / f64::from(img.0);
        format!(
            "<div class=\"logo\" style=\"{side}:{:.3}mm;top:{:.3}mm;width:{w:.3}mm;height:{h:.3}mm;transform:rotate({:.1}deg)\"><img alt=\"{}\" src=\"{}\" style=\"left:{:.3}mm;top:{:.3}mm;width:{iw:.3}mm;height:{ih:.3}mm;clip-path:inset({:.3}% {:.3}% {:.3}% {:.3}%)\"></div>",
            self.x - w / 2.0,
            self.y - h / 2.0,
            self.rotation,
            esc(alt),
            esc(src),
            w / 2.0 - (c.x + c.w / 2.0) * iw,
            h / 2.0 - (c.y + c.h / 2.0) * ih,
            c.y * 100.0,
            (1.0 - c.x - c.w) * 100.0,
            (1.0 - c.y - c.h) * 100.0,
            c.x * 100.0,
        )
    }
}

/// One logo as the editor gets it.
#[derive(Debug, Clone, Serialize)]
pub struct LogoInfo {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub placement: LogoPlacement,
    /// Placed by hand and remembered (else the automatic place).
    pub saved: bool,
    /// False = the built-in GeekNet logo.
    pub own: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportLogos {
    pub business_name: String,
    /// None = the stored picture can't be read.
    pub business: Option<LogoInfo>,
    /// None = this customer has no logo.
    pub client: Option<LogoInfo>,
}

pub const BUSINESS: &str = "logo_place:business";

pub fn client_key(client_id: i64) -> String {
    format!("logo_place:client:{client_id}")
}

impl Store {
    /// The logo of the business, or the built-in one.
    pub(crate) fn business_logo(&self) -> Result<(String, bool)> {
        Ok(match self.brand_logo()? {
            Some(l) => (l, true),
            None => (format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(DEFAULT_LOGO)), false),
        })
    }

    fn logo_info(&self, key: &str, data_url: String, own: bool) -> Result<Option<LogoInfo>> {
        let Ok((_, width, height)) = crate::brand::validate_logo_data_url(&data_url) else { return Ok(None) };
        let saved: Option<LogoPlacement> = self.get_setting(key)?.and_then(|v| serde_json::from_str(&v).ok());
        let img = (width, height);
        Ok(Some(LogoInfo { data_url, width, height, placement: saved.map_or_else(|| LogoPlacement::auto(img), |p| p.fit(img)), saved: saved.is_some(), own }))
    }

    pub fn report_logos(&self, client_id: i64) -> Result<ReportLogos> {
        let (data, own) = self.business_logo()?;
        let client = match self.client_logo(client_id)? {
            Some(l) => self.logo_info(&client_key(client_id), l, true)?,
            None => None,
        };
        Ok(ReportLogos { business_name: self.branding()?.business_name, business: self.logo_info(BUSINESS, data, own)?, client })
    }

    /// Remember where the logos stand: the business logo for every report, the customer's for that customer.
    /// None = back to the automatic place.
    pub fn save_logo_places(&self, client_id: i64, places: &LogoPair, actor: &str) -> Result<()> {
        let now = self.report_logos(client_id)?;
        let client = client_key(client_id);
        for (key, info, place) in [(BUSINESS, now.business, places.business), (client.as_str(), now.client, places.client)] {
            match (info, place) {
                (Some(i), Some(p)) => self.set_setting(key, &serde_json::to_string(&p.fit((i.width, i.height)))?)?,
                _ => self.forget_logo_place(key)?,
            }
        }
        self.audit(actor, "logo_places", &format!("client {client_id}"), "ok", None)
    }

    /// Another picture has another shape, so its place starts again.
    pub(crate) fn forget_logo_place(&self, key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM settings WHERE key=?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        img: (u32, u32),
        /// None = the automatic place.
        place: Option<LogoPlacement>,
        fit: LogoPlacement,
        bounds: (f64, f64),
        seen: (u32, u32, u32, u32),
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.011
    }

    /// The same cases run in the editor's tests (`__tests__/logos.test.tsx`).
    #[test]
    fn the_shared_cases_give_the_same_numbers_here_and_in_the_editor() {
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/fixtures/logo_cases.json")).unwrap();
        assert!(cases.len() > 5);
        for c in cases {
            let p = c.place.map_or_else(|| LogoPlacement::auto(c.img), |p| p.fit(c.img));
            let f = c.fit;
            for (a, b) in [(p.width, f.width), (p.x, f.x), (p.y, f.y), (p.rotation, f.rotation), (p.zoom, f.zoom), (p.crop.x, f.crop.x), (p.crop.y, f.crop.y), (p.crop.w, f.crop.w), (p.crop.h, f.crop.h)] {
                assert!(near(a, b), "{}: {p:?} is not {f:?}", c.name);
            }
            let b = p.bounds(c.img);
            assert!(near(b.0, c.bounds.0) && near(b.1, c.bounds.1), "{}: {b:?}", c.name);
            assert_eq!(p.seen(c.img), c.seen, "{}", c.name);
            assert!(inside(&p, c.img), "{}: outside the strip", c.name);
        }
    }

    /// Inside the strip, to a thousandth of a mm.
    fn inside(p: &LogoPlacement, img: (u32, u32)) -> bool {
        let (w, h) = p.bounds(img);
        let near = 1e-3;
        w <= HEAD_W + near && h <= HEAD_H + near && p.x - w / 2.0 >= -near && p.x + w / 2.0 <= HEAD_W + near && p.y - h / 2.0 >= -near && p.y + h / 2.0 <= HEAD_H + near
    }

    #[test]
    fn extreme_shapes_stay_in_the_strip_and_a_second_fit_changes_nothing() {
        for img in [(1, 4000), (4000, 1), (3, 2000), (10, 1777), (100, 4000), (560, 132), (37, 41)] {
            for crop in [(1.0, 1.0), (0.05, 1.0), (1.0, 0.05), (0.3333, 0.7777)] {
                for rotation in [0.0, 0.1, 33.3, 45.0, 89.9, 90.0, 180.0] {
                    for width in [0.0, 5.0, 23.4567, 178.0] {
                        let p = LogoPlacement { crop: Crop { x: 0.0, y: 0.0, w: crop.0, h: crop.1 }, width, x: 500.0, y: -5.0, rotation, zoom: 1.0 }.fit(img);
                        let again = p.fit(img);
                        assert!(p.width > 0.0 && inside(&p, img) && inside(&again, img), "{img:?} {p:?}");
                        assert_eq!(again, p, "{img:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_report_takes_only_a_picture_of_what_is_seen() {
        let pic = |w: u32, h: u32, c: u8| crate::brand::tests::data("image/png", &crate::brand::tests::whole_png(w, h, c));
        let (img, all) = ((400, 200), pic(400, 200, 1));
        let p = LogoPlacement { crop: Crop { x: 0.25, y: 0.1, w: 0.5, h: 0.8 }, width: 28.0, x: 20.0, y: 13.0, rotation: 5.0, zoom: 2.0 };
        assert_eq!(p.fit(img), p);
        assert_eq!(p.seen(img), (150, 60, 100, 80));
        assert!(p.for_report(&all, img, None).is_err(), "hidden parts never go out quietly");
        for wrong in [pic(400, 200, 1), pic(100, 50, 1), pic(200, 160, 1)] {
            assert!(p.for_report(&all, img, Some(&wrong)).is_err());
        }
        let cut = pic(100, 80, 2);
        let (data, q) = p.for_report(&all, img, Some(&cut)).unwrap();
        assert_eq!((data, q.crop, q.zoom, q.width, q.rotation), (cut, Crop::default(), 1.0, 28.0, 5.0));
        assert!(near(q.frame((100, 80)).1, p.frame(img).1), "the same frame on the page");
        // nothing hidden: the picture itself, at any size and turn
        let whole = LogoPlacement { zoom: 0.5, rotation: 90.0, ..LogoPlacement::auto(img) };
        assert_eq!(whole.for_report(&all, img, None).unwrap(), (all, whole));
    }

    #[test]
    fn numbers_that_are_not_numbers_become_the_automatic_ones() {
        let p = LogoPlacement { crop: Crop { x: f64::NAN, y: f64::INFINITY, w: f64::NAN, h: f64::NAN }, width: f64::NAN, x: f64::NAN, y: f64::NAN, rotation: f64::INFINITY, zoom: f64::NAN }.fit((400, 100));
        assert_eq!((p.crop, p.rotation, p.zoom, p.y), (Crop::default(), 0.0, 1.0, 13.0));
        assert!(!p.html("data:", "x", (400, 100), "left").contains("NaN"));
    }

    #[test]
    fn places_are_remembered_for_each_owner_and_forgotten_with_the_picture() {
        let png = |w: u32, h: u32| {
            let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            v.extend_from_slice(&w.to_be_bytes());
            v.extend_from_slice(&h.to_be_bytes());
            v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(v))
        };
        let s = Store::open_in_memory().unwrap();
        let c = s.add_client("C", "client", None, None).unwrap();
        let l = s.report_logos(c).unwrap();
        let b = l.business.unwrap();
        assert_eq!((b.width, b.own, b.saved, l.client.is_none()), (560, false, false, true));
        s.set_client_logo(c, Some(&png(300, 300))).unwrap();
        let place = LogoPlacement { width: 18.0, x: 30.0, rotation: 90.0, ..LogoPlacement::auto((300, 300)) };
        s.save_logo_places(c, &LogoPair { business: None, client: Some(place) }, "owner").unwrap();
        let l = s.report_logos(c).unwrap();
        assert!(!l.business.unwrap().saved);
        let mine = l.client.unwrap();
        assert_eq!((mine.saved, mine.placement.x, mine.placement.rotation), (true, 30.0, 90.0));
        s.set_client_logo(c, Some(&png(900, 100))).unwrap();
        assert!(!s.report_logos(c).unwrap().client.unwrap().saved);
    }
}
