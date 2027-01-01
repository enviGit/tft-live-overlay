//! Pictures of the screen. Reading the screen the old way (GDI) makes Windows
//! put the whole picture together once more for every part, and the game has to
//! share the graphics card with that. Desktop Duplication hands over the picture
//! that is there anyway. Where it does not work, the old way is still there.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HMODULE, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::{
                D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE,
                D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
                ID3D11DeviceContext, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter,
                IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HALFTONE, HBITMAP, HDC, HGDIOBJ,
                ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
            },
        },
    },
    core::{Interface, Result},
};

use crate::screen::Image;

/// A game that runs at 30 pictures a second has shown a new one by then.
const NEXT_PICTURE: Duration = Duration::from_millis(35);
/// The first picture can take longer.
const FIRST_PICTURE: Duration = Duration::from_millis(200);
/// Windows keeps working for a duplication even if nobody looks.
const IDLE: Duration = Duration::from_secs(5);
/// How long the old way is good enough after the new one has failed.
const RETRY: Duration = Duration::from_secs(20);

static GRABS: AtomicU32 = AtomicU32::new(0);

/// How often Windows had to hand over the screen so far, for tests.
pub fn grabs() -> u32 {
    GRABS.load(Ordering::Relaxed)
}

#[derive(Default)]
pub struct Lens {
    duplicate: Option<Duplicate>,
    failed: Option<Instant>,
    used: Option<Instant>,
}

// SAFETY: whoever owns the lens is the only one who uses it. Objects of Direct3D
// 11 and DXGI are not bound to the thread that made them.
unsafe impl Send for Lens {}

impl Lens {
    /// Takes the newest picture for everything that `capture` is asked for.
    pub fn open(&mut self, area: &RECT) {
        self.used = Some(Instant::now());
        let fits = |one: &Duplicate| holds(&one.place, area);
        if self.duplicate.as_ref().is_some_and(fits) && self.renew() {
            return;
        }
        // Another screen, another mode, or the first time.
        self.duplicate = None;
        if self.failed.is_some_and(|failed| failed.elapsed() < RETRY) {
            return;
        }
        self.duplicate = Duplicate::new(area).ok().flatten();
        let works = self.duplicate.is_some() && self.renew();
        self.failed = (!works).then(Instant::now);
    }

    fn renew(&mut self) -> bool {
        let works = self
            .duplicate
            .as_mut()
            .is_some_and(|one| one.renew().is_ok());
        if !works {
            self.duplicate = None;
        }
        works
    }

    /// Lets go of the screen when nobody has looked for a while.
    pub fn rest(&mut self) {
        if self.used.is_some_and(|used| used.elapsed() >= IDLE) {
            *self = Self {
                failed: self.failed,
                ..Self::default()
            };
        }
    }

    pub fn is_quick(&self) -> bool {
        self.duplicate.as_ref().is_some_and(|one| one.is_ready)
    }

    /// Copies a part of the screen, enlarged `scale` times, within `max_side`
    /// pixels.
    pub fn capture(
        &mut self,
        from: &RECT,
        scale: f32,
        max_side: u32,
    ) -> std::result::Result<Image, String> {
        let (w, h) = (from.right - from.left, from.bottom - from.top);
        let fit = (max_side as f32 / w.max(h) as f32).min(scale);
        let out_w = ((w as f32 * fit) as i32).max(1);
        let out_h = ((h as f32 * fit) as i32).max(1);
        let ready = self.duplicate.as_mut().filter(|one| one.is_ready);
        let image = ready.and_then(|one| one.part(from).ok().flatten());
        let image = match image {
            Some(image) if (out_w, out_h) == (w, h) => Some(image),
            Some(image) => resize(&image, out_w, out_h),
            None => copy(from, out_w, out_h),
        };
        image.ok_or_else(|| "Windows returned no screen image".into())
    }
}

/// The picture of one screen, kept on the graphics card.
struct Duplicate {
    place: RECT,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    output: IDXGIOutputDuplication,
    /// Nothing has to be copied for a program that holds a picture, so it is
    /// given back only right before the next one.
    is_held: bool,
    picture: ID3D11Texture2D,
    is_ready: bool,
    /// What the processor can read, as large as the largest part so far.
    tray: Option<(ID3D11Texture2D, u32, u32)>,
}

impl Duplicate {
    /// None when the window does not lie on a single screen that stands upright.
    fn new(area: &RECT) -> Result<Option<Self>> {
        // SAFETY: plain calls, and all pointers are to locals that outlive them.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            for number in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(number) else {
                    break;
                };
                for number in 0.. {
                    let Ok(output) = adapter.EnumOutputs(number) else {
                        break;
                    };
                    let place = output.GetDesc()?.DesktopCoordinates;
                    if !holds(&place, area) {
                        continue;
                    }
                    let (mut device, mut context) = (None, None);
                    D3D11CreateDevice(
                        &adapter.cast::<IDXGIAdapter>()?,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_FLAG::default(),
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        Some(&mut context),
                    )?;
                    let (Some(device), Some(context)) = (device, context) else {
                        return Ok(None);
                    };
                    let output = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    let size = output.GetDesc().ModeDesc;
                    let (w, h) = (place.right - place.left, place.bottom - place.top);
                    if (size.Width, size.Height) != (w as u32, h as u32) {
                        return Ok(None);
                    }
                    let Some(picture) = texture(&device, size.Width, size.Height, false)? else {
                        return Ok(None);
                    };
                    return Ok(Some(Self {
                        place,
                        device,
                        context,
                        output,
                        is_held: false,
                        picture,
                        is_ready: false,
                        tray: None,
                    }));
                }
            }
        }
        Ok(None)
    }

    /// Takes the newest picture, if there is a newer one.
    fn renew(&mut self) -> Result<()> {
        let wait = if self.is_ready {
            NEXT_PICTURE
        } else {
            FIRST_PICTURE
        };
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut found = None;
            // SAFETY: the locals outlive the calls, and a picture is given back
            // only when it was taken.
            unsafe {
                if std::mem::take(&mut self.is_held) {
                    self.output.ReleaseFrame()?;
                }
                let taken =
                    self.output
                        .AcquireNextFrame(left.as_millis() as u32, &mut info, &mut found);
                match taken {
                    Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
                    taken => taken?,
                }
                self.is_held = true;
                // Otherwise only the mouse has moved.
                if info.LastPresentTime != 0
                    && let Some(found) = found
                {
                    GRABS.fetch_add(1, Ordering::Relaxed);
                    let found: ID3D11Texture2D = found.cast()?;
                    self.context.CopyResource(&self.picture, &found);
                    self.is_ready = true;
                    return Ok(());
                }
            }
            if left.is_zero() {
                return Ok(());
            }
        }
    }

    /// None when it does not lie on this screen.
    fn part(&mut self, from: &RECT) -> Result<Option<Image>> {
        if !holds(&self.place, from) {
            return Ok(None);
        }
        let (left, top) = (from.left - self.place.left, from.top - self.place.top);
        let (width, height) = (from.right - from.left, from.bottom - from.top);
        let [left, top, width, height] = [left, top, width, height].map(|one| one as u32);
        let (w, h) = self.tray.as_ref().map_or((0, 0), |(_, w, h)| (*w, *h));
        if w < width || h < height {
            let (w, h) = (w.max(width), h.max(height));
            self.tray = texture(&self.device, w, h, true)?.map(|one| (one, w, h));
        }
        let Some((tray, ..)) = &self.tray else {
            return Ok(None);
        };
        let wanted = D3D11_BOX {
            left,
            top,
            front: 0,
            right: left + width,
            bottom: top + height,
            back: 1,
        };
        let row = width as usize * 4;
        let mut pixels = Vec::with_capacity(row * height as usize);
        // SAFETY: the part lies within both textures. The rows are read between
        // `Map` and `Unmap`, and each of them holds `row` bytes at least.
        unsafe {
            self.context
                .CopySubresourceRegion(tray, 0, 0, 0, 0, &self.picture, 0, Some(&wanted));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(tray, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..height as usize {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            self.context.Unmap(tray, 0);
        }
        Ok(Some(Image::opaque(width, height, pixels)))
    }
}

/// Whether `part` lies within `place`.
fn holds(place: &RECT, part: &RECT) -> bool {
    place.left <= part.left
        && place.top <= part.top
        && place.right >= part.right
        && place.bottom >= part.bottom
}

fn texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    is_tray: bool,
) -> Result<Option<ID3D11Texture2D>> {
    let (usage, access): (D3D11_USAGE, u32) = if is_tray {
        (D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32)
    } else {
        (D3D11_USAGE_DEFAULT, 0)
    };
    let wanted = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: usage,
        BindFlags: 0,
        CPUAccessFlags: access,
        MiscFlags: 0,
    };
    let mut made = None;
    // SAFETY: both locals outlive the call.
    unsafe { device.CreateTexture2D(&wanted, None, Some(&mut made))? };
    Ok(made)
}

/// A bitmap in memory that GDI draws on, with the pixels in reach.
struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut c_void,
    bytes: usize,
}

impl Sheet {
    fn new(width: i32, height: i32) -> Option<Self> {
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // negative = top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the locals outlive the calls; the handles live in the sheet.
        unsafe {
            let bitmap =
                CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                previous,
                bits,
                bytes: width as usize * height as usize * 4,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the bitmap has that many bytes and lives as long as the sheet.
        // GDI may still have work for it, which `GdiFlush` brings to an end.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            std::slice::from_raw_parts_mut(self.bits.cast::<u8>(), self.bytes)
        }
    }

    /// Draws a part of `from` over all of the sheet.
    fn draw(&mut self, [w, h]: [i32; 2], from: HDC, part: [i32; 4]) -> bool {
        let [x, y, from_w, from_h] = part;
        // SAFETY: both contexts are alive.
        unsafe {
            // Smooths what is resized; a plain copy is cheaper without it.
            if (w, h) != (from_w, from_h) {
                SetStretchBltMode(self.dc, HALFTONE);
            }
            StretchBlt(
                self.dc,
                0,
                0,
                w,
                h,
                Some(from),
                x,
                y,
                from_w,
                from_h,
                SRCCOPY,
            )
            .as_bool()
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: the sheet owns its handles.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn resize(image: &Image, width: i32, height: i32) -> Option<Image> {
    let (from_w, from_h) = (image.width as i32, image.height as i32);
    let mut from = Sheet::new(from_w, from_h)?;
    from.pixels().copy_from_slice(&image.pixels);
    let mut to = Sheet::new(width, height)?;
    to.draw([width, height], from.dc, [0, 0, from_w, from_h])
        .then(|| Image::opaque(width as u32, height as u32, to.pixels().to_vec()))
}

pub fn old(from: &RECT, width: u32, height: u32) -> Image {
    copy(from, width as i32, height as i32).unwrap()
}

/// The old way.
fn copy(from: &RECT, width: i32, height: i32) -> Option<Image> {
    GRABS.fetch_add(1, Ordering::Relaxed);
    let (w, h) = (from.right - from.left, from.bottom - from.top);
    let mut to = Sheet::new(width, height)?;
    // SAFETY: the context of the screen is released right after its use.
    let copied = unsafe {
        let screen = GetDC(None);
        let copied = to.draw([width, height], screen, [from.left, from.top, w, h]);
        ReleaseDC(None, screen);
        copied
    };
    copied.then(|| Image::opaque(width as u32, height as u32, to.pixels().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_window_has_to_lie_on_one_screen() {
        let screen = sides(1920, 0, 3840, 1080);
        assert!(holds(&screen, &sides(1920, 0, 3840, 1080)));
        assert!(holds(&screen, &sides(2000, 10, 2100, 20)));
        assert!(!holds(&screen, &sides(1900, 10, 2100, 20)));
        assert!(!holds(&screen, &sides(0, 0, 1920, 1080)));
    }

    #[test]
    fn resized_pictures_keep_their_sides() {
        let mut pixels = vec![0; 8 * 4 * 4];
        for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *pixel = if at % 8 < 4 {
                [200, 0, 0, 0]
            } else {
                [0, 0, 100, 0]
            };
        }
        let image = Image::opaque(8, 4, pixels);
        for (width, height) in [(16, 8), (4, 2)] {
            let other = resize(&image, width, height).unwrap();
            assert_eq!((other.width, other.height), (width as u32, height as u32));
            let pixels = other.pixels.as_chunks::<4>().0;
            assert_eq!(pixels[0], [200, 0, 0, 255]);
            assert_eq!(pixels[pixels.len() - 1], [0, 0, 100, 255]);
        }
    }
}
