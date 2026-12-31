//! A top-down 32-bit DIB lets Windows show the complete first frame atomically.
use anyhow::{Result, ensure};
use image::RgbaImage;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub struct Surface {
    dc: HDC,
    dib: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut [u8; 4],
    size: SIZE,
}

impl Surface {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        // SAFETY: private DC and top-down 32bpp bitmap. On success both are
        // owned by Surface and released on the same thread by Drop.
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = size.cx;
            info.bmiHeader.biHeight = -size.cy;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let dc = CreateCompatibleDC(null_mut());
            ensure!(!dc.is_null(), "Cannot allocate launch DC");
            let mut bits = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() {
                DeleteDC(dc);
                anyhow::bail!("Cannot allocate launch bitmap");
            }
            let previous = SelectObject(dc, dib);
            if previous.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(dib);
                anyhow::bail!("Cannot select launch bitmap");
            }
            Ok(Self {
                dc,
                dib,
                previous,
                bits: bits.cast(),
                size,
            })
        }
    }

    pub fn present(
        &mut self,
        window: &Window,
        image: &RgbaImage,
        corner: Option<(u32, u32)>,
        visible: bool,
    ) -> Result<()> {
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            anyhow::bail!("Expected Win32 launch surface");
        };
        let hwnd = handle.hwnd.get() as _;
        let (w, h) = image.dimensions();
        let (left, top) = corner.unwrap_or_default();
        ensure!(
            (w, h) == (self.size.cx as u32, self.size.cy as u32) && left < w && top < h,
            "Invalid launch bounds"
        );
        let dirty = RECT {
            left: left as i32,
            top: top as i32,
            right: self.size.cx,
            bottom: self.size.cy,
        };
        let origin = POINT { x: 0, y: 0 };
        let first = corner.is_none();
        // SAFETY: &mut self exclusively borrows the DIB, the dimensions match,
        // and each row occupies width * 4 bytes, already DWORD-aligned.
        unsafe {
            if first {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as i32);
            }
            let pixels = std::slice::from_raw_parts_mut(self.bits, w as usize * h as usize);
            for y in top..h {
                let start = (y * w + left) as usize;
                let end = ((y + 1) * w) as usize;
                for (out, rgba) in pixels[start..end]
                    .iter_mut()
                    .zip(image.as_raw()[4 * start..4 * end].as_chunks::<4>().0)
                {
                    *out = [rgba[2], rgba[1], rgba[0], rgba[3]];
                }
            }
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: null(),
                psize: &self.size,
                hdcSrc: self.dc,
                pptSrc: &origin,
                crKey: 0,
                pblend: null(),
                dwFlags: ULW_OPAQUE,
                prcDirty: if first { null() } else { &dirty },
            };
            ensure!(
                UpdateLayeredWindowIndirect(hwnd, &info) != 0,
                "Launch surface failed: {}",
                std::io::Error::last_os_error()
            );
            if first && visible {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the previous selection is restored before deleting the bitmap.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}
