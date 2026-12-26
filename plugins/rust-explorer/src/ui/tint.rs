//! Cache small premultiplied sprites. The shared shell image list stays intact.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Controls::HIMAGELIST;

#[derive(Default)]
struct Cache {
    source: (HIMAGELIST, i32, i32, u32, u8),
    images: std::collections::HashMap<i32, HBITMAP>,
}

impl Drop for Cache {
    fn drop(&mut self) {
        for (_, image) in self.images.drain() { unsafe { DeleteObject(image); } }
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

// White minus black gives the uncovered fraction, including antialiased edges.
fn pixel(black: u32, white: u32, ink: u32, amount: u8) -> u32 {
    let alpha = 255 - (white & 255).saturating_sub(black & 255);
    // Both the black-background sample and its luminance are already premultiplied.
    // At 50% retain half the source chroma. Scale the palette contribution by brightness
    // so dark outlines stay dark and white paper retains its highlights.
    let red = ((black >> 16) & 255).min(alpha);
    let green = ((black >> 8) & 255).min(alpha);
    let blue = (black & 255).min(alpha);
    let luma = (54 * red + 183 * green + 19 * blue + 128) >> 8;
    let channel = |source: u32, shift: u32| {
        let tint = ((ink >> shift) & 255) * luma / 255;
        let weight = u32::from(amount.min(100));
        (2 * (100 - weight) * source + weight * (luma + tint) + 100) / 200
    };
    alpha << 24 | channel(red, 0) << 16 | channel(green, 8) << 8 | channel(blue, 16)
}

unsafe fn sprite(dc: HDC, (list, w, h, ink, amount): (HIMAGELIST, i32, i32, u32, u8), index: i32) -> HBITMAP {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -2 * h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = ptr::null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if bitmap.is_null() { return bitmap; }
    let old = SelectObject(dc, bitmap);
    PatBlt(dc, 0, 0, w, h, BLACKNESS);
    PatBlt(dc, 0, h, w, h, WHITENESS);
    let ok = ImageList_Draw(list, index, dc, 0, 0, ILD_TRANSPARENT) != 0
        && ImageList_Draw(list, index, dc, 0, h, ILD_TRANSPARENT) != 0;
    SelectObject(dc, old);
    if !ok { DeleteObject(bitmap); return ptr::null_mut(); }
    GdiFlush();
    let count = (w * h) as usize;
    let (dark, light) = std::slice::from_raw_parts_mut(bits.cast::<u32>(), count * 2).split_at_mut(count);
    for (a, b) in dark.iter_mut().zip(light) { *a = pixel(*a, *b, ink, amount); }
    bitmap
}

pub(crate) unsafe fn draw(list: HIMAGELIST, index: i32, dc: HDC, r: RECT) -> bool {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if !(1..=128).contains(&w) || !(1..=128).contains(&h) { return false; }
    let mem = CreateCompatibleDC(dc);
    if mem.is_null() { return false; }
    let ok = CACHE.with_borrow_mut(|cache| {
        let key = (list, w, h, look::roles().folder, preferences::strength());
        if cache.source != key || cache.images.len() >= 512 {
            *cache = Cache { source: key, images: Default::default() };
        }
        let image = *cache.images.entry(index).or_insert_with(|| sprite(mem, key, index));
        if image.is_null() { return false; }
        let old = SelectObject(mem, image);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let result = AlphaBlend(dc, r.left, r.top, w, h, mem, 0, 0, w, h, blend);
        SelectObject(mem, old);
        result != 0
    });
    DeleteDC(mem);
    ok
}

#[cfg(test)]
mod tests {
    use super::pixel;
    #[test]
    fn transparent_edges_and_colour_order() {
        assert_eq!(pixel(0, 0xffffff, 0x429cd8, 50), 0);
        assert_eq!(pixel(0xffffff, 0xffffff, 0x429cd8, 50), 0xfff5e6d0);
        assert_eq!(pixel(0x808080, 0xffffff, 0xffffff, 50), 0x80808080);
    }

    #[test]
    fn distinct_colours_keep_their_dominant_channel_and_shadows() {
        let amber = 0x429cd8;
        let red = pixel(0xff0000, 0xff0000, amber, 50);
        let blue = pixel(0x0000ff, 0x0000ff, amber, 50);
        assert!(red >> 16 & 255 > red & 255);
        assert!(blue & 255 > blue >> 16 & 255);
        assert_eq!(pixel(0, 0, amber, 50), 0xff000000);
        assert_eq!(pixel(0x808080, 0xffffff, amber, 50), 0x807b7468);
    }

    #[test]
    fn strength_preserves_alpha_and_scales_chroma() {
        let sample = |level| pixel(0x800000, 0xff7f7f, 0xffffff, level);
        assert_eq!(sample(0), 0x80800000);
        assert_eq!(sample(100), 0x801b1b1b);
        assert_eq!(sample(50), 0x804e0e0e);
    }
}
