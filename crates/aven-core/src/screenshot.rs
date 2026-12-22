//! Pictures of the page in front, taken because the person asked: what is
//! visible, or the whole page. The bounds, the part they keep and the name a
//! saved picture gets are decided here; the engine only takes the picture.

/// The longest side of a picture, in its own pixels. Chromium draws a page
/// through textures of this size, and repeats or blanks what goes past it.
pub const MAX_SIDE: u32 = 16_384;
/// The most pixels a picture holds: a whole 4K screen, five times over.
pub const MAX_PIXELS: u64 = 40_000_000;
/// The most a picture may weigh as PNG.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

/// How much of the page the person wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Visible,
    /// From its top to its bottom, or to the bound.
    Whole,
}

/// Why there is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No web page in front.
    NoPage,
    /// The page in front is asleep.
    Asleep,
    /// The page is not on screen yet, or no longer.
    Hidden,
    /// The page fills the screen, over everything else.
    FullScreen,
    /// The page went elsewhere while it was taken.
    Moved,
    /// Over the bounds, whatever is cut.
    TooLarge,
    Failed,
}

/// A picture as the engine took it: PNG, at the page's real size.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The page goes on past what the picture shows.
    pub cut: bool,
}

/// Never the picture itself: it is the person's page.
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("bytes", &self.png.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .field("cut", &self.cut)
            .finish()
    }
}

impl Picture {
    /// The PNG bytes an engine answered with, when they are a PNG within
    /// the bounds.
    pub fn admit(png: Vec<u8>, cut: bool) -> Result<Self, Refusal> {
        if png.len() > MAX_BYTES {
            return Err(Refusal::TooLarge);
        }
        let (width, height) = png_size(&png).ok_or(Refusal::Failed)?;
        if !fits(width, height) {
            return Err(Refusal::TooLarge);
        }
        Ok(Self {
            png,
            width,
            height,
            cut,
        })
    }
}

/// Whether a picture of this size is within the bounds.
pub fn fits(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_SIDE
        && height <= MAX_SIDE
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// The size a PNG says it has, from its first chunk.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let rest = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let header = rest.get(..16)?;
    if &header[4..8] != b"IHDR" {
        return None;
    }
    let side = |at: usize| {
        header
            .get(at..at + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_be_bytes)
    };
    Some((side(8)?, side(12)?))
}

/// The part of a page a whole picture shows, in the page's own pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WholePage {
    pub width: f64,
    pub height: f64,
    pub cut: bool,
}

/// What of a `width` by `height` page fits a picture drawn at `density`
/// picture pixels per page pixel. The top is kept; none when the numbers
/// make no sense.
pub fn whole_page(width: f64, height: f64, density: f64) -> Option<WholePage> {
    if ![width, height, density].iter().all(|n| n.is_finite())
        || width < 1.0
        || height < 1.0
        || !(0.05..=32.0).contains(&density)
    {
        return None;
    }
    let side = f64::from(MAX_SIDE);
    // Rounded down, so the picture drawn from it never lands past a bound.
    let across = (width * density).min(side).floor().max(1.0);
    let most = (MAX_PIXELS as f64 / across).floor().min(side);
    let down = (height * density).floor().min(most).max(1.0);
    let cut = width * density > side || height * density > most;
    Some(WholePage {
        width: if width * density > side {
            across / density
        } else {
            width
        },
        height: if height * density > most {
            down / density
        } else {
            height
        },
        cut,
    })
}

/// A rectangle of a picture, in the picture's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Part {
    /// The rectangle as far as a `width` by `height` picture goes; none
    /// when nothing of it is left.
    pub fn within(self, width: u32, height: u32) -> Option<Self> {
        if self.x >= width || self.y >= height {
            return None;
        }
        let part = Self {
            width: self.width.min(width - self.x),
            height: self.height.min(height - self.y),
            ..self
        };
        (part.width > 0 && part.height > 0).then_some(part)
    }

    /// Whether it leaves nothing of a `width` by `height` picture out.
    pub fn is_all_of(self, width: u32, height: u32) -> bool {
        self.x == 0 && self.y == 0 && self.width >= width && self.height >= height
    }
}

/// When a picture was taken, on the person's clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The longest a site's name goes in a file name.
const MAX_SITE_CHARS: usize = 80;

/// The site a picture is named after: the host alone, never the address.
pub fn site_of(url: &url::Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.chars().take(MAX_SITE_CHARS).collect()
}

/// The name a saved picture gets, before a number tells two of the same
/// second apart: the site and the local time, safe on every system.
pub fn file_name(site: &str, at: Moment) -> String {
    let site = site.trim();
    let site = if site.is_empty() { "page" } else { site };
    crate::downloads::safe_filename(&format!(
        "{site} {:04}-{:02}-{:02} {:02}.{:02}.{:02}.png",
        at.year, at.month, at.day, at.hour, at.minute, at.second
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes
    }

    #[test]
    fn a_picture_is_admitted_with_the_size_it_says_and_refused_past_the_bounds() {
        let picture = Picture::admit(png(1920, 1080), false).expect("a picture");
        assert_eq!((picture.width, picture.height), (1920, 1080));
        for (width, height) in [(16_385, 10), (10, 16_385), (16_384, 16_384), (0, 5)] {
            assert_eq!(
                Picture::admit(png(width, height), false),
                Err(Refusal::TooLarge),
                "{width}x{height}"
            );
        }
        assert_eq!(
            Picture::admit(vec![0; MAX_BYTES + 1], false),
            Err(Refusal::TooLarge)
        );
        for broken in [
            Vec::new(),
            b"\xff\xd8\xff".to_vec(),
            png(10, 10)[..20].to_vec(),
        ] {
            assert_eq!(Picture::admit(broken, false), Err(Refusal::Failed));
        }
    }

    #[test]
    fn a_picture_never_prints_itself() {
        let picture = Picture::admit(png(3, 2), true).expect("a picture");
        assert_eq!(
            format!("{picture:?}"),
            "Picture { bytes: 24, width: 3, height: 2, cut: true }"
        );
    }

    #[test]
    fn a_page_within_the_bounds_is_taken_whole() {
        assert_eq!(
            whole_page(1000.0, 5000.0, 1.5),
            Some(WholePage {
                width: 1000.0,
                height: 5000.0,
                cut: false
            })
        );
    }

    #[test]
    fn a_page_past_a_bound_keeps_its_top_and_says_it_is_cut() {
        // Too tall for a texture.
        let tall = whole_page(1000.0, 100_000.0, 1.0).expect("a page");
        assert_eq!(
            (tall.width, tall.height, tall.cut),
            (1000.0, 16_384.0, true)
        );
        // The same page on a dense screen shows half as much of itself.
        let dense = whole_page(1000.0, 100_000.0, 2.0).expect("a page");
        assert_eq!((dense.height, dense.cut), (8192.0, true));
        // Wide enough for the pixels to run out before the side does.
        let wide = whole_page(4000.0, 16_000.0, 1.0).expect("a page");
        assert_eq!((wide.height, wide.cut), (10_000.0, true));
        for (width, height, density) in [
            (1000.0, 100_000.0, 1.25),
            (4000.0, 16_000.0, 1.75),
            (90_000.0, 90_000.0, 3.0),
        ] {
            let page = whole_page(width, height, density).expect("a page");
            assert!(page.cut);
            assert!(fits(
                (page.width * density).floor() as u32,
                (page.height * density).floor() as u32
            ));
        }
    }

    #[test]
    fn a_page_size_that_makes_no_sense_is_refused() {
        for (width, height, density) in [
            (0.0, 100.0, 1.0),
            (100.0, 0.0, 1.0),
            (f64::NAN, 100.0, 1.0),
            (100.0, f64::INFINITY, 1.0),
            (100.0, 100.0, 0.0),
            (100.0, 100.0, 1000.0),
        ] {
            assert_eq!(whole_page(width, height, density), None);
        }
    }

    #[test]
    fn a_part_stops_at_the_pictures_edge_and_none_of_it_is_no_part() {
        let part = |x, y, width, height| Part {
            x,
            y,
            width,
            height,
        };
        assert_eq!(
            part(10, 20, 30, 40).within(100, 100),
            Some(part(10, 20, 30, 40))
        );
        assert_eq!(
            part(90, 95, 30, 40).within(100, 100),
            Some(part(90, 95, 10, 5))
        );
        assert_eq!(
            part(0, 0, u32::MAX, u32::MAX).within(100, 100),
            Some(part(0, 0, 100, 100))
        );
        for outside in [part(100, 0, 5, 5), part(0, 100, 5, 5), part(5, 5, 0, 5)] {
            assert_eq!(outside.within(100, 100), None);
        }
        assert!(part(0, 0, 100, 100).is_all_of(100, 100));
        assert!(!part(0, 1, 100, 99).is_all_of(100, 100));
    }

    #[test]
    fn a_name_is_the_site_and_the_time_and_never_the_address() {
        let at = Moment {
            year: 2026,
            month: 3,
            day: 7,
            hour: 9,
            minute: 5,
            second: 2,
        };
        let site = |address: &str| site_of(&url::Url::parse(address).expect("an address"));
        assert_eq!(
            file_name(&site("https://www.example.com/a?token=secret#b"), at),
            "example.com 2026-03-07 09.05.02.png"
        );
        assert_eq!(file_name("", at), "page 2026-03-07 09.05.02.png");
        // An address written as numbers has colons, which no file name takes.
        let name = file_name(&site("http://[::1]:8080/"), at);
        assert!(crate::downloads::valid_filename(&name), "{name}");
        // A folder in the name goes nowhere.
        assert_eq!(file_name("../../evil", at), "evil 2026-03-07 09.05.02.png");
        let long = file_name(&site(&format!("https://{}.example/", "a".repeat(60))), at);
        assert!(crate::downloads::valid_filename(&long));
    }
}
