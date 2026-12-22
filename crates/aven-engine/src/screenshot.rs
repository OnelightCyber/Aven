//! A picture of a page, taken through its view's DevTools channel: the
//! browser draws it, and nothing runs in the page. Each side of the request
//! is made and read here, so the bounds can be checked without a view.

use aven_core::screenshot::{whole_page, Picture, Refusal, MAX_BYTES};

/// What `Page.captureScreenshot` is sent for what is on screen.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn visible_request() -> String {
    serde_json::json!({ "format": "png", "captureBeyondViewport": false }).to_string()
}

/// What it is sent for the whole page, and whether the page goes on past it.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, PartialEq)]
pub(crate) struct WholeRequest {
    pub(crate) parameters: String,
    pub(crate) cut: bool,
}

/// The request for a page of the size `Page.getLayoutMetrics` answered with.
/// The page's own pixels say how much of it there is, the screen's how large
/// its picture gets, and the clip is wanted in the window's, which are the
/// page's by its zoom.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn whole_request(metrics: Option<&str>) -> Option<WholeRequest> {
    let metrics: serde_json::Value = serde_json::from_str(metrics?).ok()?;
    let number = |at: &str| metrics.pointer(at).and_then(serde_json::Value::as_f64);
    let width = number("/cssContentSize/width")?;
    let height = number("/cssContentSize/height")?;
    let drawn = number("/contentSize/width")?;
    let zoom = number("/cssVisualViewport/zoom").unwrap_or(1.0);
    if !(0.1..=10.0).contains(&zoom) {
        return None;
    }
    let page = whole_page(width, height, drawn / width)?;
    Some(WholeRequest {
        parameters: serde_json::json!({
            "format": "png",
            "captureBeyondViewport": true,
            "clip": {
                "x": 0,
                "y": 0,
                "width": page.width * zoom,
                "height": page.height * zoom,
                "scale": 1,
            },
        })
        .to_string(),
        cut: page.cut,
    })
}

/// The picture in a `Page.captureScreenshot` answer. Refused before it is
/// decoded when it could only be over the bound.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn picture(answer: Option<&str>, cut: bool) -> Result<Picture, Refusal> {
    use base64::Engine as _;
    let answer = answer.ok_or(Refusal::Failed)?;
    // The answer is little more than the picture, written four for three.
    if answer.len() > MAX_BYTES.div_ceil(3) * 4 + 1_024 {
        return Err(Refusal::TooLarge);
    }
    let answer: serde_json::Value = serde_json::from_str(answer).map_err(|_| Refusal::Failed)?;
    let png = answer
        .get("data")
        .and_then(serde_json::Value::as_str)
        .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
        .ok_or(Refusal::Failed)?;
    Picture::admit(png, cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn metrics(width: f64, height: f64, density: f64, zoom: f64) -> String {
        serde_json::json!({
            "contentSize": { "width": width * density, "height": height * density },
            "cssContentSize": { "width": width, "height": height },
            "cssVisualViewport": { "zoom": zoom },
        })
        .to_string()
    }

    fn sent(request: &WholeRequest) -> serde_json::Value {
        serde_json::from_str(&request.parameters).expect("json")
    }

    #[test]
    fn what_is_on_screen_is_asked_for_as_it_is() {
        let sent: serde_json::Value = serde_json::from_str(&visible_request()).expect("json");
        assert_eq!(sent["format"], "png");
        assert_eq!(sent["captureBeyondViewport"], false);
        assert!(sent.get("clip").is_none());
    }

    #[test]
    fn a_whole_page_is_asked_for_in_the_windows_pixels() {
        let whole = whole_request(Some(&metrics(800.0, 3000.0, 1.875, 1.25))).expect("a request");
        assert!(!whole.cut);
        let sent = sent(&whole);
        assert_eq!(sent["captureBeyondViewport"], true);
        assert_eq!(sent["clip"]["width"], 1000.0);
        assert_eq!(sent["clip"]["height"], 3750.0);
        assert_eq!(sent["clip"]["scale"], 1);
    }

    #[test]
    fn a_page_too_tall_is_cut_at_the_bound_and_says_so() {
        let whole = whole_request(Some(&metrics(1000.0, 90_000.0, 2.0, 1.0))).expect("a request");
        assert!(whole.cut);
        assert_eq!(sent(&whole)["clip"]["height"], 8192.0);
    }

    #[test]
    fn a_page_that_does_not_say_its_size_is_not_pictured() {
        for broken in [
            None,
            Some("not json"),
            Some("{}"),
            Some(r#"{"cssContentSize":{"width":0,"height":10},"contentSize":{"width":0}}"#),
        ] {
            assert_eq!(whole_request(broken), None);
        }
        assert_eq!(
            whole_request(Some(&metrics(100.0, 100.0, 1.0, 900.0))),
            None
        );
    }

    #[test]
    fn only_a_png_within_the_bounds_comes_back() {
        let answer = |bytes: &[u8]| {
            serde_json::json!({
                "data": base64::engine::general_purpose::STANDARD.encode(bytes)
            })
            .to_string()
        };
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(640u32.to_be_bytes());
        png.extend(480u32.to_be_bytes());
        let taken = picture(Some(&answer(&png)), true).expect("a picture");
        assert_eq!((taken.width, taken.height, taken.cut), (640, 480, true));
        assert_eq!(taken.png, png);

        assert_eq!(picture(None, false), Err(Refusal::Failed));
        assert_eq!(picture(Some("{}"), false), Err(Refusal::Failed));
        assert_eq!(
            picture(Some(r#"{"data":"%%%"}"#), false),
            Err(Refusal::Failed)
        );
        assert_eq!(
            picture(Some(&answer(b"\xff\xd8\xff\xe0jpeg")), false),
            Err(Refusal::Failed)
        );
        let heavy = format!(r#"{{"data":"{}"}}"#, "A".repeat(MAX_BYTES / 3 * 4 + 4_096));
        assert_eq!(picture(Some(&heavy), false), Err(Refusal::TooLarge));
    }
}
