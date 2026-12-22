//! Pictures of the page in front: taken by the shell, kept here while the
//! person chooses the part they want, then copied or saved.
//!
//! The interface is shown the picture and answers with a rectangle; what is
//! cropped, copied and written comes from the bytes kept here. One picture is
//! kept at a time, in memory alone, and it goes with the choice. Neither the
//! page's site nor the file's name is ever logged.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aven_app::{Handle, PageShot};
use aven_core::screenshot::{file_name, Area, Part, Refusal, MAX_PIXELS};
use aven_ipc::{
    ScreenshotAnswerV1, ScreenshotAreaV1, ScreenshotKeepV1, ScreenshotKeptV1, ScreenshotPartV1,
    ScreenshotRefusalV1, ScreenshotTakenV1,
};
use tauri::{Manager as _, WebviewWindow};

use crate::{authorize, shutdown_started, CallerPolicy};

/// How long a page that was held off gets to be on screen again.
const BACK_WITHIN: Duration = Duration::from_secs(2);
const TRY_AGAIN_AFTER: Duration = Duration::from_millis(120);
/// How many names are tried before a folder is given up on.
const MAX_NAMES: usize = 1_000;

/// The path the kept picture is shown under, to the main window alone.
const PATH: &str = "/screenshot/";

struct Kept {
    id: u64,
    shot: Arc<PageShot>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
static TAKEN: AtomicU64 = AtomicU64::new(0);

fn keep(shot: PageShot) -> (u64, Arc<PageShot>) {
    let id = TAKEN.fetch_add(1, Ordering::Relaxed) + 1;
    let shot = Arc::new(shot);
    let kept = Kept {
        id,
        shot: shot.clone(),
    };
    *KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(kept);
    (id, shot)
}

fn kept(id: &str) -> Option<Arc<PageShot>> {
    let kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    kept.as_ref()
        .filter(|kept| kept.id.to_string() == id)
        .map(|kept| kept.shot.clone())
}

fn forget(id: &str) {
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if kept.as_ref().is_some_and(|kept| kept.id.to_string() == id) {
        *kept = None;
    }
}

/// The kept picture a request from the window `label` names, if it may.
pub(crate) fn requested(
    label: &str,
    method: &tauri::http::Method,
    path: &str,
) -> Option<Arc<PageShot>> {
    (label == crate::MAIN_LABEL && *method == tauri::http::Method::GET)
        .then(|| path.strip_prefix(PATH))
        .flatten()
        .and_then(kept)
}

fn address(id: u64) -> String {
    let origin = if cfg!(target_os = "windows") {
        format!("http://{}.localhost", crate::tab_previews::SCHEME)
    } else {
        format!("{}://localhost", crate::tab_previews::SCHEME)
    };
    format!("{origin}{PATH}{id}")
}

fn told(refusal: Refusal) -> ScreenshotRefusalV1 {
    match refusal {
        Refusal::NoPage => ScreenshotRefusalV1::NoPage,
        Refusal::Asleep => ScreenshotRefusalV1::Asleep,
        Refusal::Hidden => ScreenshotRefusalV1::Hidden,
        Refusal::FullScreen => ScreenshotRefusalV1::FullScreen,
        Refusal::Moved => ScreenshotRefusalV1::Moved,
        Refusal::TooLarge => ScreenshotRefusalV1::TooLarge,
        Refusal::Failed => ScreenshotRefusalV1::Failed,
    }
}

/// Asks until the page is on screen: the interface has just given it back its
/// place, and the page takes a moment to be there.
fn patiently<T>(
    mut ask: impl FnMut() -> Result<T, Refusal>,
    within: Duration,
    pause: Duration,
) -> Result<T, Refusal> {
    let started = Instant::now();
    loop {
        match ask() {
            Err(Refusal::Hidden) if started.elapsed() < within => std::thread::sleep(pause),
            answer => return answer,
        }
    }
}

/// Takes a picture of the page in front and keeps it for the person to
/// choose from. It replaces the one kept before.
#[tauri::command]
#[specta::specta]
pub(crate) async fn screenshot_take(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    area: ScreenshotAreaV1,
) -> ScreenshotAnswerV1 {
    let refused = |reason| ScreenshotAnswerV1::Refused { reason };
    if !authorize(&caller, CallerPolicy::Main, "screenshot_take") || shutdown_started(&app) {
        return refused(ScreenshotRefusalV1::Failed);
    }
    // One at a time: each may hold a large picture.
    static ADMISSION: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let Ok(_permit) = ADMISSION.try_acquire() else {
        return refused(ScreenshotRefusalV1::Failed);
    };
    let (area, limit) = match area {
        ScreenshotAreaV1::Visible => (Area::Visible, Duration::from_secs(5)),
        ScreenshotAreaV1::Whole => (Area::Whole, Duration::from_secs(20)),
    };
    let shell = app.state::<Handle>().inner().clone();
    let taken = tokio::task::spawn_blocking(move || {
        patiently(
            || {
                shell
                    .take_screenshot(area)
                    .recv_timeout(limit)
                    .unwrap_or(Err(Refusal::Failed))
            },
            BACK_WITHIN,
            TRY_AGAIN_AFTER,
        )
    })
    .await
    .unwrap_or(Err(Refusal::Failed));
    match taken {
        Ok(shot) => {
            let (id, shot) = keep(shot);
            ScreenshotAnswerV1::Taken(ScreenshotTakenV1 {
                id: id.to_string(),
                address: address(id),
                width: shot.picture.width,
                height: shot.picture.height,
                cut: shot.picture.cut,
                left: shot.place.x,
                top: shot.place.y,
                shown_width: shot.place.width,
                shown_height: shot.place.height,
            })
        }
        Err(refusal) => refused(told(refusal)),
    }
}

/// The part of a picture the person chose, ready to go out.
struct Chosen {
    png: Vec<u8>,
    /// Decoded, when it had to be.
    pixels: Option<image::RgbImage>,
}

fn decode(png: &[u8]) -> Option<image::DynamicImage> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    // Four bytes a pixel, and as much again to decode them in.
    limits.max_alloc = Some(MAX_PIXELS * 8);
    reader.limits(limits);
    reader.decode().ok()
}

fn choose(shot: &PageShot, part: Option<ScreenshotPartV1>, decoded: bool) -> Option<Chosen> {
    let (width, height) = (shot.picture.width, shot.picture.height);
    let part = match part {
        None => None,
        Some(part) => Some(
            Part {
                x: part.x,
                y: part.y,
                width: part.width,
                height: part.height,
            }
            .within(width, height)?,
        )
        .filter(|part| !part.is_all_of(width, height)),
    };
    let Some(part) = part else {
        // The whole picture goes out as the page drew it.
        return Some(Chosen {
            pixels: if decoded {
                Some(decode(&shot.picture.png)?.into_rgb8())
            } else {
                None
            },
            png: shot.picture.png.clone(),
        });
    };
    let pixels = decode(&shot.picture.png)?
        .crop_imm(part.x, part.y, part.width, part.height)
        .into_rgb8();
    let mut png = Vec::new();
    pixels
        .write_with_encoder(image::codecs::png::PngEncoder::new(&mut png))
        .ok()?;
    Some(Chosen {
        png,
        pixels: Some(pixels),
    })
}

/// The picture as a device independent bitmap: what every program that takes
/// a picture reads, for the ones that do not read PNG.
fn bitmap(pixels: &image::RgbImage) -> Option<Vec<u8>> {
    const HEADER: usize = 40;
    let (width, height) = pixels.dimensions();
    let line = (width as usize * 3).next_multiple_of(4);
    let size = line.checked_mul(height as usize)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(HEADER + size).ok()?;
    bytes.extend((HEADER as u32).to_le_bytes());
    bytes.extend(i32::try_from(width).ok()?.to_le_bytes());
    bytes.extend(i32::try_from(height).ok()?.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(24u16.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(u32::try_from(size).ok()?.to_le_bytes());
    bytes.extend([0; 16]);
    // Its lines go from the bottom up, blue first.
    for row in pixels.rows().rev() {
        for pixel in row {
            let [red, green, blue] = pixel.0;
            bytes.extend([blue, green, red]);
        }
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    (bytes.len() == HEADER + size).then_some(bytes)
}

/// Writes the picture to `folder` under `name`, or the next free name after
/// it: what is there stays as it is, and a picture is there whole or not at
/// all.
fn save(folder: &Path, name: &str, png: &[u8]) -> bool {
    let write = || -> std::io::Result<bool> {
        let mut file = tempfile::Builder::new()
            .prefix(".aven-")
            .suffix(".tmp")
            .tempfile_in(folder)?;
        file.write_all(png)?;
        file.as_file().sync_all()?;
        for index in 0..MAX_NAMES {
            let name = aven_core::downloads::collision_filename(name, index);
            match file.persist_noclobber(folder.join(name)) {
                Ok(_) => return Ok(true),
                Err(taken) if taken.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    file = taken.file;
                }
                Err(refused) => return Err(refused.error),
            }
        }
        Ok(false)
    };
    write().unwrap_or(false)
}

/// Hands the PNG and the bitmap to the clipboard, and says whether it took
/// them; the flag keeps them out of its history.
type ToClipboard<'a> = dyn Fn(&[u8], &[u8], bool) -> bool + 'a;

/// Where the picture goes.
enum Way<'a> {
    /// The folder to save it in, when there is one.
    Folder(Option<PathBuf>),
    Clipboard(&'a ToClipboard<'a>),
}

fn finish(shot: &PageShot, part: Option<ScreenshotPartV1>, way: Way<'_>) -> ScreenshotKeptV1 {
    let refused = |reason| ScreenshotKeptV1::Refused { reason };
    let copying = matches!(way, Way::Clipboard(_));
    let Some(chosen) = choose(shot, part, copying) else {
        return refused(ScreenshotRefusalV1::Failed);
    };
    match way {
        Way::Folder(folder) => {
            let name = file_name(&shot.site, shot.at);
            if folder.is_some_and(|folder| save(&folder, &name, &chosen.png)) {
                ScreenshotKeptV1::Saved
            } else {
                refused(ScreenshotRefusalV1::Disk)
            }
        }
        Way::Clipboard(copy) => {
            let bitmap = chosen.pixels.as_ref().and_then(bitmap);
            // The decoded picture is let go before the clipboard takes its
            // own copies.
            drop(chosen.pixels);
            if bitmap.is_some_and(|bitmap| copy(&chosen.png, &bitmap, shot.private)) {
                ScreenshotKeptV1::Copied
            } else {
                refused(ScreenshotRefusalV1::Clipboard)
            }
        }
    }
}

/// The folder downloads go to, as the person set it for this profile.
async fn download_folder(
    app: &tauri::AppHandle,
    profile: aven_core::ids::ProfileId,
) -> Option<PathBuf> {
    use aven_core::downloads::{DownloadCall, DownloadCompletion, DownloadResponse};
    let (send, receive) = tokio::sync::oneshot::channel();
    let asked = app
        .state::<Handle>()
        .inner()
        .clone()
        .dispatch(aven_app::Command::DownloadCall {
            expected_profile: profile,
            call: Box::new(DownloadCall::Preferences),
            done: DownloadCompletion::new(move |response| {
                let _ = send.send(response);
            }),
        });
    if !asked {
        return None;
    }
    match tokio::time::timeout(Duration::from_secs(5), receive).await {
        Ok(Ok(DownloadResponse::Preferences { preferences, .. })) => preferences
            .directory
            .map(PathBuf::from)
            .or_else(|| app.path().download_dir().ok()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn copy(owner: Option<isize>, png: &[u8], bitmap: &[u8], private: bool) -> bool {
    // Another program may hold the clipboard for a moment.
    (0..5).any(|attempt| {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(40));
        }
        crate::private_clipboard::native::copy_picture(owner, png, bitmap, private)
    })
}

/// Copies or saves the kept picture, or the part of it the person chose. The
/// picture stays kept when it could not be done, to be tried again.
#[tauri::command]
#[specta::specta]
pub(crate) async fn screenshot_finish(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    id: String,
    part: Option<ScreenshotPartV1>,
    keep: ScreenshotKeepV1,
) -> ScreenshotKeptV1 {
    let refused = |reason| ScreenshotKeptV1::Refused { reason };
    if !authorize(&caller, CallerPolicy::Main, "screenshot_finish") || shutdown_started(&app) {
        return refused(ScreenshotRefusalV1::Failed);
    }
    let Some(shot) = kept(&id) else {
        return refused(ScreenshotRefusalV1::Gone);
    };
    let folder = match keep {
        ScreenshotKeepV1::Save => download_folder(&app, shot.profile).await,
        ScreenshotKeepV1::Copy => None,
    };
    #[cfg(target_os = "windows")]
    let owner = caller.hwnd().ok().map(|window| window.0 as isize);
    let done = tokio::task::spawn_blocking(move || match keep {
        ScreenshotKeepV1::Save => finish(&shot, part, Way::Folder(folder)),
        #[cfg(target_os = "windows")]
        ScreenshotKeepV1::Copy => finish(
            &shot,
            part,
            Way::Clipboard(&|png, bitmap, private| copy(owner, png, bitmap, private)),
        ),
        #[cfg(not(target_os = "windows"))]
        ScreenshotKeepV1::Copy => finish(&shot, part, Way::Clipboard(&|_, _, _| false)),
    })
    .await
    .unwrap_or_else(|_| refused(ScreenshotRefusalV1::Failed));
    if !matches!(done, ScreenshotKeptV1::Refused { .. }) {
        forget(&id);
    }
    done
}

/// Lets go of the kept picture: the person chose nothing.
#[tauri::command]
#[specta::specta]
pub(crate) fn screenshot_drop(caller: WebviewWindow, id: String) {
    if authorize(&caller, CallerPolicy::Main, "screenshot_drop") {
        forget(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aven_core::screenshot::{Moment, Picture};
    use std::cell::RefCell;

    /// A picture whose pixels tell where they are.
    fn picture(width: u32, height: u32) -> Vec<u8> {
        let pixels = image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([x as u8, y as u8, 200, 255])
        });
        let mut png = Vec::new();
        pixels
            .write_with_encoder(image::codecs::png::PngEncoder::new(&mut png))
            .expect("a picture");
        png
    }

    fn shot(png: Vec<u8>, private: bool) -> PageShot {
        PageShot {
            picture: Picture::admit(png, false).expect("admitted"),
            place: aven_core::geometry::Rect::default(),
            site: "example.com".into(),
            profile: aven_core::ids::ProfileId::from(1),
            private,
            at: Moment {
                year: 2026,
                month: 3,
                day: 7,
                hour: 9,
                minute: 5,
                second: 2,
            },
        }
    }

    fn part(x: u32, y: u32, width: u32, height: u32) -> Option<ScreenshotPartV1> {
        Some(ScreenshotPartV1 {
            x,
            y,
            width,
            height,
        })
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .expect("the folder")
            .map(|entry| entry.expect("a file").file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_whole_picture_is_saved_as_the_page_drew_it_and_never_over_another() {
        let folder = tempfile::tempdir().expect("a folder");
        let shot = shot(picture(6, 4), false);
        for chosen in [None, part(0, 0, 6, 4), part(0, 0, 900, 900)] {
            let to = Some(folder.path().to_path_buf());
            assert_eq!(
                finish(&shot, chosen, Way::Folder(to)),
                ScreenshotKeptV1::Saved
            );
        }
        assert_eq!(
            files(folder.path()),
            [
                "example.com 2026-03-07 09.05.02 (1).png",
                "example.com 2026-03-07 09.05.02 (2).png",
                "example.com 2026-03-07 09.05.02.png",
            ]
        );
        for name in files(folder.path()) {
            assert_eq!(
                std::fs::read(folder.path().join(name)).expect("the file"),
                shot.picture.png
            );
        }
    }

    #[test]
    fn a_part_is_cut_from_the_bytes_kept_here() {
        let folder = tempfile::tempdir().expect("a folder");
        let shot = shot(picture(20, 10), false);
        let to = Some(folder.path().to_path_buf());
        // It goes past the right edge, and stops there.
        assert_eq!(
            finish(&shot, part(15, 2, 50, 3), Way::Folder(to)),
            ScreenshotKeptV1::Saved
        );
        let saved = std::fs::read(folder.path().join(&files(folder.path())[0])).expect("the file");
        let saved = decode(&saved).expect("a picture").into_rgb8();
        assert_eq!(saved.dimensions(), (5, 3));
        assert_eq!(saved.get_pixel(0, 0).0, [15, 2, 200]);
        assert_eq!(saved.get_pixel(4, 2).0, [19, 4, 200]);
    }

    #[test]
    fn a_rectangle_outside_the_picture_is_refused() {
        let shot = shot(picture(6, 4), false);
        for outside in [part(6, 0, 1, 1), part(0, 4, 1, 1), part(1, 1, 0, 2)] {
            assert_eq!(
                finish(&shot, outside, Way::Clipboard(&|_, _, _| true)),
                ScreenshotKeptV1::Refused {
                    reason: ScreenshotRefusalV1::Failed
                }
            );
        }
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_said_and_leaves_nothing() {
        let folder = tempfile::tempdir().expect("a folder");
        let refused = ScreenshotKeptV1::Refused {
            reason: ScreenshotRefusalV1::Disk,
        };
        let shot = shot(picture(6, 4), false);
        assert_eq!(finish(&shot, None, Way::Folder(None)), refused);
        let gone = folder.path().join("gone");
        assert_eq!(finish(&shot, None, Way::Folder(Some(gone))), refused);
        assert!(files(folder.path()).is_empty());
    }

    #[test]
    fn a_copy_goes_out_as_png_and_as_a_bitmap_and_says_when_it_is_private() {
        let copied = RefCell::new(Vec::new());
        let copy = |png: &[u8], bitmap: &[u8], private: bool| {
            copied
                .borrow_mut()
                .push((png.to_vec(), bitmap.to_vec(), private));
            true
        };
        for private in [false, true] {
            assert_eq!(
                finish(&shot(picture(3, 2), private), None, Way::Clipboard(&copy)),
                ScreenshotKeptV1::Copied
            );
        }
        let copied = copied.into_inner();
        assert_eq!(copied[0].0, picture(3, 2));
        assert_eq!([copied[0].2, copied[1].2], [false, true]);
        let bitmap = &copied[0].1;
        assert_eq!(bitmap.len(), 40 + 2 * 12);
        assert_eq!(bitmap[..8], [40, 0, 0, 0, 3, 0, 0, 0]);
        assert_eq!(bitmap[14..16], [24, 0]);
        // The bottom line comes first, blue before red, padded to four.
        assert_eq!(bitmap[40..52], [200, 1, 0, 200, 1, 1, 200, 1, 2, 0, 0, 0]);
    }

    #[test]
    fn a_clipboard_that_refuses_is_said() {
        assert_eq!(
            finish(
                &shot(picture(3, 2), false),
                None,
                Way::Clipboard(&|_, _, _| false)
            ),
            ScreenshotKeptV1::Refused {
                reason: ScreenshotRefusalV1::Clipboard
            }
        );
    }

    #[test]
    fn one_picture_is_kept_and_only_the_main_window_sees_it() {
        use tauri::http::Method;
        let (first, _) = keep(shot(picture(3, 2), false));
        let (second, _) = keep(shot(picture(4, 2), true));
        let path = |id: u64| format!("/screenshot/{id}");
        assert!(requested("main", &Method::GET, &path(first)).is_none());
        let shown = requested("main", &Method::GET, &path(second)).expect("the picture");
        assert_eq!(shown.picture.width, 4);
        for (label, method, path) in [
            ("panel", Method::GET, path(second)),
            ("content", Method::GET, path(second)),
            ("main", Method::POST, path(second)),
            ("main", Method::GET, format!("/screenshot/0{second}")),
            ("main", Method::GET, format!("/{second}")),
        ] {
            assert!(requested(label, &method, &path).is_none(), "{label} {path}");
        }
        assert!(address(second).ends_with(&path(second)));
        // A stale one takes nothing with it.
        forget(&first.to_string());
        assert!(kept(&second.to_string()).is_some());
        forget(&second.to_string());
        assert!(kept(&second.to_string()).is_none());
    }

    #[test]
    fn a_page_coming_back_is_waited_for_and_another_refusal_is_not() {
        let mut asked = 0;
        let taken = patiently(
            || {
                asked += 1;
                if asked < 3 {
                    Err(Refusal::Hidden)
                } else {
                    Ok(asked)
                }
            },
            Duration::from_secs(5),
            Duration::ZERO,
        );
        assert_eq!(taken, Ok(3));
        let mut asked = 0;
        let refused: Result<(), _> = patiently(
            || {
                asked += 1;
                Err(Refusal::Moved)
            },
            Duration::from_secs(5),
            Duration::ZERO,
        );
        assert_eq!((refused, asked), (Err(Refusal::Moved), 1));
        let never: Result<(), _> =
            patiently(|| Err(Refusal::Hidden), Duration::ZERO, Duration::ZERO);
        assert_eq!(never, Err(Refusal::Hidden));
    }
}
