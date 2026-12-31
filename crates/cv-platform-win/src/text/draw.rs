//! Drawing text with DirectWrite, into memory (ADR 0062, 0067, 0068, 0071).
//!
//! - [`TextDrawer::draw`]: a run at 1x, for cv-core's `text_check`; [`TextDrawer::draw_resized`]: the
//!   same at the sizes it may have when the program rounded the one it reports.
//! - [`TextDrawer::place`]: the runs that passed, laid out at the zoomed size, as glyph masks and
//!   where they go. The size, the spread, the baseline and the underline are the check's own, times
//!   the scale, so what is drawn large is what was checked small.
//!
//! A font that is not installed and letters in colour give nothing. For a letter its font does not
//! have, DirectWrite's layout takes another font, at both sizes alike. Page text is never logged.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    mem::{size_of, transmute_copy},
    slice,
    sync::Arc,
};

use cv_core::{
    ScreenRect,
    screen_text::{CheckedRun, GlyphMask, PlacedGlyph, PlacedRun, TextRun, WidthFit, baseline, rounded_sizes, width_fit},
    text_check::{Coverage, Drawn},
};
use windows::{
    Win32::{
        Foundation::{DWRITE_E_NOCOLOR, E_INVALIDARG, RECT},
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
                ID2D1SolidColorBrush,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL,
                DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_GLYPH_OFFSET,
                DWRITE_GLYPH_RUN, DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_GRID_FIT_MODE_DISABLED, DWRITE_LINE_METRICS,
                DWRITE_MATRIX, DWRITE_MEASURING_MODE, DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_STRIKETHROUGH, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TEXTURE_ALIASED_1x1, DWRITE_UNDERLINE,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteFactory2,
                IDWriteFontCollection, IDWriteFontFace, IDWriteInlineObject, IDWritePixelSnapping_Impl,
                IDWriteTextLayout, IDWriteTextLayout1, IDWriteTextRenderer, IDWriteTextRenderer_Impl,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{
                BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
                DeleteObject, GdiFlush, HBITMAP, HDC, SelectObject,
            },
        },
    },
    core::{BOOL, ComObject, HSTRING, IUnknown, Interface, Ref, Result, implement, w},
};

/// The longest side of a glyph's mask: the atlas can be no larger (ADR 0062).
const MASK_SIDE_MAX: i32 = 8192;

/// Why a run is not drawn. The picture stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotDrawn {
    /// Its font is not in the system's collection.
    NotInstalled,
    /// Its letters are too much wider or narrower than its rectangle.
    Width,
    /// It has letters in colour, such as emoji.
    Colour,
    /// DirectWrite or Direct2D refused.
    Failed,
}

/// The runs that can be drawn, for a `TextScene`, and the masks they point into.
#[derive(Debug, Default)]
pub struct Placed {
    pub runs: Vec<PlacedRun>,
    /// One for each font, glyph and size.
    pub masks: Vec<Arc<GlyphMask>>,
}

/// Draws text with DirectWrite. For one thread; COM need not be started on it.
pub struct TextDrawer {
    dwrite: IDWriteFactory2,
    fonts: IDWriteFontCollection,
    target: ID2D1DCRenderTarget,
    black: ID2D1SolidColorBrush,
    /// The masks of the last [`place`](Self::place), so that one that comes again is not made again.
    masks: HashMap<MaskKey, Mask>,
}

/// A font face by its address, the glyph, the bits of the size, and whether it is of text from right
/// to left.
type MaskKey = (usize, u16, u32, bool);

/// A glyph drawn at the size of its key.
struct Mask {
    /// Kept so that no other face gets its address.
    _face: IDWriteFontFace,
    /// Its top left corner from the point the glyph stands on.
    left: i32,
    top: i32,
    /// `None` for a glyph with nothing to see, such as a space.
    mask: Option<Arc<GlyphMask>>,
}

impl TextDrawer {
    pub fn new() -> Result<Self> {
        unsafe {
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            dwrite.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or_else(windows::core::Error::empty)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                // One unit is one pixel.
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let black = target.CreateSolidColorBrush(&D2D1_COLOR_F { a: 1.0, ..Default::default() }, None)?;
            Ok(Self { dwrite: dwrite.cast()?, fonts, target, black, masks: HashMap::new() })
        }
    }

    // ── At 1x ────────────────────────────────────────────────────────────────

    /// The run at 1x in a picture as big as its rectangle, without its underline. `scale` is the
    /// display scale, 1 at 100%.
    pub fn draw(&self, run: &TextRun, scale: f32) -> std::result::Result<Drawn, NotDrawn> {
        let (ascent, descent) = self
            .font(&run.font, DWRITE_FONT_WEIGHT(run.weight.into()), run.italic)
            .ok_or(NotDrawn::NotInstalled)?;
        let mut size_px = run.size_px;
        let layout = |size_px| self.layout(run, size_px).map_err(|_| NotDrawn::Failed);
        let mut text = layout(size_px)?;
        let mut fit = width_fit(text.widths, run.rect.width, scale);
        if fit == WidthFit::Rescale {
            size_px *= scale;
            text = layout(size_px)?;
            fit = width_fit(text.widths, run.rect.width, 1.0);
        }
        let WidthFit::Spread(all) = fit else { return Err(NotDrawn::Width) };
        text.glyphs(&self.dwrite)?;
        let spread = all / text.whole.length.max(1) as f32;
        let baseline = baseline(run.rect.height, ascent, descent, size_px);
        let coverage = text.spread(spread).and_then(|()| self.picture(&text, &run.rect, baseline));
        Ok(Drawn { coverage: coverage.map_err(|_| NotDrawn::Failed)?, baseline, size_px, spread })
    }

    /// The run at the other sizes it may have, when the one `drawn` has comes from a rounded one
    /// (ADR 0071), with nothing spread between its letters. A size that can't be drawn is left out.
    pub fn draw_resized(&self, run: &TextRun, drawn: &Drawn) -> Vec<Drawn> {
        let font = self.font(&run.font, DWRITE_FONT_WEIGHT(run.weight.into()), run.italic);
        let (Some((ascent, descent)), Ok(text)) = (font, self.layout(run, drawn.size_px)) else { return Vec::new() };
        let sizes = rounded_sizes(run.size_px, drawn.size_px / run.size_px, text.widths, run.rect.width);
        let at = |size_px: f32| {
            let baseline = baseline(run.rect.height, ascent, descent, size_px);
            let coverage = self.picture(&self.layout(run, size_px).ok()?, &run.rect, baseline).ok()?;
            Some(Drawn { coverage, baseline, size_px, spread: 0.0 })
        };
        sizes.into_iter().filter_map(at).collect()
    }

    /// How much wider the run's rectangle is than the run drawn at its reported size; `None` when its
    /// font is not installed. For [`page_scale`](cv_core::screen_text::page_scale).
    pub fn width_ratio(&self, run: &TextRun) -> Option<f32> {
        self.font(&run.font, DWRITE_FONT_WEIGHT(run.weight.into()), run.italic)?;
        let width = self.layout(run, run.size_px).ok()?.widths[0];
        (width > 0.0).then(|| run.rect.width as f32 / width)
    }

    /// The font's ascent and descent for a size of 1; `None` when it is not installed.
    fn font(&self, family: &str, weight: DWRITE_FONT_WEIGHT, italic: bool) -> Option<(f32, f32)> {
        let (mut index, mut exists) = (0, BOOL(0));
        let style = if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        let mut m = DWRITE_FONT_METRICS::default();
        unsafe {
            self.fonts.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists).ok()?;
            if !exists.as_bool() {
                return None;
            }
            let family = self.fonts.GetFontFamily(index).ok()?;
            family.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style).ok()?.GetMetrics(&mut m);
        }
        let em = f32::from(m.designUnitsPerEm);
        Some((f32::from(m.ascent) / em, f32::from(m.descent) / em))
    }

    fn layout(&self, run: &TextRun, size_px: f32) -> Result<Text> {
        let style = if run.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        let text: Vec<u16> = run.text.encode_utf16().collect();
        let whole = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                &HSTRING::from(run.font.as_str()),
                None::<&IDWriteFontCollection>,
                DWRITE_FONT_WEIGHT(run.weight.into()),
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                size_px,
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.dwrite.CreateTextLayout(&text, &format, 1.0e5, 1.0e4)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let (mut lines, mut count) = ([DWRITE_LINE_METRICS::default(); 1], 0);
            layout.GetLineMetrics(Some(&mut lines), &mut count)?;
            Ok(Text {
                layout,
                whole,
                baseline: lines[0].baseline,
                widths: [metrics.width, metrics.widthIncludingTrailingWhitespace],
            })
        }
    }

    /// `text` in a picture as big as `rect`, its letters standing on row `baseline`.
    fn picture(&self, text: &Text, rect: &ScreenRect, baseline: i32) -> Result<Coverage> {
        let (width, height) = (rect.width as usize, rect.height as usize);
        // Direct2D puts a line's baseline on a whole pixel: the nearest is the one wanted.
        let top = (baseline as f32 - text.baseline).round() as i32;
        // Room above, as the layout may start over the rectangle's top.
        let room = top.unsigned_abs() as usize;
        let dib = Dib::new(width, height + 2 * room)?;
        let part = RECT { left: 0, top: room as i32 + top, right: width as i32, bottom: dib.height as i32 };
        // SAFETY: as in `pixels`; nothing else reads it here. White, where nothing is drawn.
        unsafe { std::ptr::write_bytes(dib.bits, 0xFF, dib.width * dib.height * 4) };
        unsafe {
            self.target.BindDC(dib.dc, &part)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
            self.target.DrawTextLayout(Default::default(), &text.layout, &self.black, D2D1_DRAW_TEXT_OPTIONS_NONE);
            self.target.EndDraw(None, None)?;
        }
        let values = dib.pixels()[room * width..][..height * width].iter();
        let values = values.map(|p| 1.0 - f32::from(p[1]) / 255.0).collect();
        Ok(Coverage { width, height, values })
    }

    // ── At the zoomed size ───────────────────────────────────────────────────

    /// The runs at `scale` output pixels for one screen pixel. One that can't be drawn, or has
    /// nothing to see, is left out. Masks made for the call before are used again.
    pub fn place(&mut self, runs: &[CheckedRun], scale: f32) -> Placed {
        let mut placed = Placed::default();
        let mut used: HashMap<MaskKey, usize> = HashMap::new();
        for run in runs {
            let Ok(glyphs) = self.glyphs_of(run, scale) else { continue };
            if glyphs.is_empty() {
                continue;
            }
            let glyphs = glyphs.into_iter().map(|(key, mask, x, y)| {
                let mask = *used.entry(key).or_insert_with(|| {
                    placed.masks.push(mask);
                    placed.masks.len() - 1
                });
                PlacedGlyph { mask, x, y }
            });
            let glyphs = glyphs.collect();
            let rect = run.run.rect;
            placed.runs.push(PlacedRun {
                rect,
                background: run.background,
                colour: run.run.colour,
                glyphs,
                underline: run.fit.underline_rect(&rect),
            });
        }
        self.masks.retain(|key, _| used.contains_key(key));
        placed
    }

    /// The masks of a run that have something to see, each with its place in screen pixels from the
    /// run's rectangle.
    #[allow(clippy::type_complexity)]
    fn glyphs_of(
        &mut self,
        checked: &CheckedRun,
        scale: f32,
    ) -> std::result::Result<Vec<(MaskKey, Arc<GlyphMask>, f32, f32)>, NotDrawn> {
        let fit = &checked.fit;
        let text = self.layout(&checked.run, fit.size_px * scale).map_err(|_| NotDrawn::Failed)?;
        text.spread(fit.spread * scale).map_err(|_| NotDrawn::Failed)?;
        // Where the line starts and what it stands on, from the rectangle.
        let (left, foot) = (f32::from(fit.shift.0), fit.baseline as f32 + f32::from(fit.shift.1));
        let mut all = Vec::new();
        for glyph in text.glyphs(&self.dwrite)? {
            let key = (glyph.face.as_raw() as usize, glyph.index, glyph.size.to_bits(), glyph.backwards);
            let mask = match self.masks.entry(key) {
                std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
                std::collections::hash_map::Entry::Vacant(new) => {
                    new.insert(whole_mask(&self.dwrite, &glyph).map_err(|_| NotDrawn::Failed)?)
                }
            };
            if let Some(shape) = &mask.mask {
                let x = left + (glyph.x + mask.left as f32) / scale;
                let y = foot + (glyph.y - text.baseline + mask.top as f32) / scale;
                all.push((key, shape.clone(), x, y));
            }
        }
        Ok(all)
    }
}

/// The size a glyph is drawn at to see whether there is anything of it.
const SMALL_PX: f32 = 64.0;

/// [`mask`], but an error for a glyph that is too large. DirectWrite says nothing then and gives an
/// empty mask, from about 1000 pixels high: its run would be drawn without that letter.
fn whole_mask(dwrite: &IDWriteFactory2, glyph: &Glyph) -> Result<Mask> {
    let large = mask(dwrite, glyph)?;
    if large.mask.is_none() && glyph.size > SMALL_PX {
        let small = Glyph { face: glyph.face.clone(), size: SMALL_PX, ..*glyph };
        if mask(dwrite, &small)?.mask.is_some() {
            return Err(E_INVALIDARG.into());
        }
    }
    Ok(large)
}

/// How much of each pixel the glyph covers, standing on a whole pixel: 17 levels of grey at any size
/// (docs/prototypes/redrawn-text.md, "Glyph masks and comparing frames"), not fitted to the pixels.
fn mask(dwrite: &IDWriteFactory2, glyph: &Glyph) -> Result<Mask> {
    let (index, advance) = (glyph.index, 0.0);
    let run = DWRITE_GLYPH_RUN {
        // SAFETY: a copy of the pointer in the same layout; `ManuallyDrop` never releases it, and
        // `glyph` keeps the face alive.
        fontFace: unsafe { transmute_copy(&glyph.face) },
        fontEmSize: glyph.size,
        glyphCount: 1,
        glyphIndices: &index,
        glyphAdvances: &advance,
        bidiLevel: glyph.backwards.into(),
        ..Default::default()
    };
    unsafe {
        let analysis = dwrite.CreateGlyphRunAnalysis(
            &run,
            None,
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            DWRITE_MEASURING_MODE_NATURAL,
            DWRITE_GRID_FIT_MODE_DISABLED,
            DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            0.0,
            0.0,
        )?;
        let bounds = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if width > MASK_SIDE_MAX || height > MASK_SIDE_MAX {
            return Err(E_INVALIDARG.into());
        }
        let mask = if width > 0 && height > 0 {
            let mut data = vec![0; width as usize * height as usize];
            analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut data)?;
            data.iter().any(|v| *v > 0).then(|| Arc::new(GlyphMask { width: width as u32, height: height as u32, data }))
        } else {
            None
        };
        Ok(Mask { _face: glyph.face.clone(), left: bounds.left, top: bounds.top, mask })
    }
}

/// A run laid out.
struct Text {
    layout: IDWriteTextLayout,
    whole: DWRITE_TEXT_RANGE,
    baseline: f32,
    /// Without and with the spaces at its end.
    widths: [f32; 2],
}

impl Text {
    /// Adds `each` after every character (ADR 0062).
    fn spread(&self, each: f32) -> Result<()> {
        let layout: IDWriteTextLayout1 = self.layout.cast()?;
        unsafe { layout.SetCharacterSpacing(0.0, each, 0.0, self.whole) }
    }

    /// Its glyphs, from the layout's top left corner; none at all when one of them has colours.
    fn glyphs(&self, dwrite: &IDWriteFactory2) -> std::result::Result<Vec<Glyph>, NotDrawn> {
        let collector = ComObject::new(Collector { dwrite: dwrite.clone(), glyphs: RefCell::default(), colour: Cell::new(false) });
        let renderer = collector.to_interface::<IDWriteTextRenderer>();
        let drawn = unsafe { self.layout.Draw(None, &renderer, 0.0, 0.0) };
        if collector.colour.get() {
            return Err(NotDrawn::Colour);
        }
        drawn.map_err(|_| NotDrawn::Failed)?;
        Ok(collector.glyphs.take())
    }
}

/// A glyph of a layout and the point it stands on: where its line has come to, so in text from right
/// to left the glyph lies before it.
struct Glyph {
    face: IDWriteFontFace,
    index: u16,
    size: f32,
    backwards: bool,
    x: f32,
    y: f32,
}

/// Takes down what a layout would draw.
#[implement(IDWriteTextRenderer)]
struct Collector {
    dwrite: IDWriteFactory2,
    glyphs: RefCell<Vec<Glyph>>,
    /// Whether something with colours was met.
    colour: Cell<bool>,
}

impl IDWritePixelSnapping_Impl for Collector_Impl {
    /// The places are wanted as they are; the magnifier's view moves by parts of a pixel anyway.
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        let none = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() };
        // SAFETY: DirectWrite hands in a place for the matrix.
        unsafe { transform.write(none) };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Collector_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        measuring: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        description: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // Anything but "no colour" counts as colour, a failure too (ADR 0067).
        let description = (!description.is_null()).then_some(description);
        let layers = unsafe { self.dwrite.TranslateColorGlyphRun(x, y, run, description, measuring, None, 0) };
        if layers.map_or_else(|e| e.code() != DWRITE_E_NOCOLOR, |_| true) {
            self.colour.set(true);
            return Ok(());
        }
        // SAFETY: DirectWrite hands in a run that is valid for this call, with `glyphCount` values in
        // each array it gives.
        let run = unsafe { &*run };
        let count = run.glyphCount as usize;
        if count == 0 {
            return Ok(());
        }
        // Sideways is for lines that run downwards; a layout like ours has none.
        let face = run.fontFace.as_ref().filter(|_| !run.isSideways.as_bool()).ok_or(E_INVALIDARG)?;
        if run.glyphIndices.is_null() || run.glyphAdvances.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let (indices, advances, offsets) = unsafe {
            (
                slice::from_raw_parts(run.glyphIndices, count),
                slice::from_raw_parts(run.glyphAdvances, count),
                (!run.glyphOffsets.is_null()).then(|| slice::from_raw_parts(run.glyphOffsets, count)),
            )
        };
        // Text from right to left starts at its right end. How far a glyph lies before the pen is the
        // font's width of it, not the advance, which has the spread in it: left to `mask`.
        let backwards = run.bidiLevel % 2 == 1;
        let way = if backwards { -1.0 } else { 1.0 };
        let mut pen = x;
        for (i, (index, advance)) in indices.iter().zip(advances).enumerate() {
            let DWRITE_GLYPH_OFFSET { advanceOffset, ascenderOffset } = offsets.map(|o| o[i]).unwrap_or_default();
            self.glyphs.borrow_mut().push(Glyph {
                face: face.clone(),
                index: *index,
                size: run.fontEmSize,
                backwards,
                x: pen + way * advanceOffset,
                y: y - ascenderOffset,
            });
            pen += way * advance;
        }
        Ok(())
    }

    /// The layout is never given an underline: the check says where it goes (ADR 0068).
    fn DrawUnderline(&self, _: *const c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

/// A picture in memory, 32 bits a pixel, that Direct2D can draw into.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    width: usize,
    height: usize,
}

impl Dib {
    fn new(width: usize, height: usize) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: the top row first.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, bits: bits.cast(), width, height })
        }
    }

    /// Blue, green, red and one unused byte for each pixel.
    fn pixels(&self) -> &[[u8; 4]] {
        let _ = unsafe { GdiFlush() };
        // SAFETY: the section is `width * height` pixels of 4 bytes and lives as long as `self`.
        unsafe { slice::from_raw_parts(self.bits.cast(), self.width * self.height) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// Real drawing with DirectWrite, into memory: no window and no UI Automation.
#[cfg(test)]
mod tests {
    use cv_core::{
        screen_text::Look,
        text_check::{Cut, Verdict, check, check_run},
    };

    use super::*;

    const FONT: &str = "Segoe UI";

    fn run(text: &str, font: &str, width: u32) -> TextRun {
        let look = Look { font: Some(font.into()), points: Some(12.0), colour: Some([0; 3]), ..Look::default() };
        TextRun::new(text, ScreenRect { left: 30, top: 50, width, height: 21 }, &look).unwrap()
    }

    /// The width the text has by itself.
    fn natural(drawer: &TextDrawer, text: &str) -> u32 {
        drawer.layout(&run(text, FONT, 1), 16.0).unwrap().widths[0].round() as u32
    }

    /// `drawn` as a picture in black on white, `down` pixels lower, with a line across `line`.
    fn cut(drawn: &Coverage, down: usize, line: std::ops::Range<usize>) -> Cut {
        let mut pixels = vec![[255; 3]; down * drawn.width];
        pixels.extend(drawn.values.iter().map(|c| [((1.0 - c) * 255.0) as u8; 3]));
        pixels.truncate(drawn.width * drawn.height);
        pixels[line.start * drawn.width..line.end * drawn.width].fill([0; 3]);
        Cut { width: drawn.width, height: drawn.height, pixels }
    }

    fn draw(drawer: &TextDrawer, run: &TextRun) -> Drawn {
        drawer.draw(run, 1.0).unwrap()
    }

    /// `run` as it comes out of the check against `cut`.
    fn checked(run: TextRun, drawn: &Drawn, cut: &Cut) -> CheckedRun {
        let verdict: Verdict = check(cut, run.colour, drawn, run.underline);
        CheckedRun { fit: verdict.fit.unwrap(), background: verdict.background, run }
    }

    /// A run that is just what the picture shows, `down` pixels lower.
    fn passed(drawer: &TextDrawer, text: &str, width: u32, down: usize) -> (CheckedRun, Drawn) {
        let run = run(text, FONT, width);
        let drawn = draw(drawer, &run);
        let cut = cut(&drawn.coverage, down, 0..0);
        (checked(run, &drawn, &cut), drawn)
    }

    #[test]
    fn drawn_text_matches_itself_and_no_other() {
        let drawer = TextDrawer::new().unwrap();
        let width = natural(&drawer, "The quick brown fox");
        let fox = draw(&drawer, &run("The quick brown fox", FONT, width));
        // Letters, inside the rectangle: some of it is covered, and none of its edge rows.
        let values = &fox.coverage.values;
        let share = values.iter().sum::<f32>() / values.len() as f32;
        assert!((0.05..0.4).contains(&share), "{share}");
        assert!(values[..fox.coverage.width].iter().all(|c| *c < 0.05));

        let look = |cut: &Cut| check(cut, [0; 3], &fox, false);
        let verdict = look(&cut(&fox.coverage, 0, 0..0));
        assert_eq!(verdict.fit.map(|f| f.shift), Some((0, 0)), "{verdict:?}");
        assert_eq!(look(&cut(&fox.coverage, 1, 0..0)).fit.map(|f| f.shift), Some((0, 1)));
        let other = draw(&drawer, &run("Accept all cookies", FONT, width));
        let verdict = look(&cut(&other.coverage, 0, 0..0));
        assert_eq!(verdict.fit, None, "{verdict:?}");
    }

    #[test]
    fn letters_stand_on_the_baseline() {
        let drawer = TextDrawer::new().unwrap();
        // Flat feet, nothing below them.
        let drawn = draw(&drawer, &run("HILTI", FONT, natural(&drawer, "HILTI")));
        let Coverage { width, values, .. } = &drawn.coverage;
        let row = |y: usize| values[y * width..][..*width].iter().sum::<f32>();
        let baseline = drawn.baseline as usize;
        assert!(row(baseline - 1) > 5.0 && row(baseline) < 1.0, "{} {}", row(baseline - 1), row(baseline));
    }

    #[test]
    fn an_underline_is_found_where_the_picture_has_it() {
        let drawer = TextDrawer::new().unwrap();
        let link = draw(&drawer, &run("Privacy policy", FONT, natural(&drawer, "Privacy policy")));
        let from = link.baseline as usize + 2;
        let verdict = check(&cut(&link.coverage, 0, from..from + 1), [0; 3], &link, true);
        assert_eq!(verdict.fit.and_then(|f| f.underline), Some((2, 1)), "{verdict:?}");
        assert_eq!(check(&cut(&link.coverage, 0, 0..0), [0; 3], &link, true).fit, None);
    }

    #[test]
    fn spread_text_reaches_its_width() {
        let drawer = TextDrawer::new().unwrap();
        let width = natural(&drawer, "Hamburg") * 110 / 100;
        let drawn = draw(&drawer, &run("Hamburg", FONT, width));
        assert!(drawn.spread > 0.5);
        let Coverage { width, height, values } = &drawn.coverage;
        let last = (0..*width).rev().find(|x| (0..*height).any(|y| values[y * width + x] > 0.5));
        assert!(last.unwrap() + 5 >= *width, "{last:?} of {width}");
    }

    #[test]
    fn a_font_not_installed_is_not_drawn() {
        let drawer = TextDrawer::new().unwrap();
        let run = run("Top stories", "No Such Font 14.1", natural(&drawer, "Top stories"));
        assert_eq!(drawer.draw(&run, 1.0), Err(NotDrawn::NotInstalled));
    }

    #[test]
    fn size_off_by_the_scale_is_drawn_larger() {
        let drawer = TextDrawer::new().unwrap();
        let mut run = run("Scaled", FONT, natural(&drawer, "Scaled") * 3 / 2);
        run.rect.height = 32;
        assert_eq!(drawer.draw(&run, 1.0), Err(NotDrawn::Width));
        assert_eq!(drawer.draw(&run, 1.5).map_or(0.0, |d| d.size_px), 24.0);
    }

    #[test]
    fn a_text_whose_size_was_rounded_still_matches() {
        // B-023, a caption as Brave gives it on Wikipedia: reported as 14 px, really 14.144, with a
        // space at its end that the rectangle leaves out.
        let drawer = TextDrawer::new().unwrap();
        let mut run = run("Ice auger patented in 1932; ", "Arial", 1);
        run.size_px = 14.0;
        let real = drawer.layout(&run, 14.144).unwrap();
        run.rect.width = real.widths[0].ceil() as u32;
        let drawn = draw(&drawer, &run);
        let picture = cut(&drawer.picture(&real, &run.rect, drawn.baseline).unwrap(), 0, 0..0);
        assert_eq!(check(&picture, run.colour, &drawn, false).fit, None);
        let verdict = check_run(&picture, &run, &drawn, || drawer.draw_resized(&run, &drawn));
        let fit = verdict.fit.unwrap_or_else(|| panic!("{verdict:?}"));
        assert!((fit.size_px - 14.144).abs() < 0.1 && fit.spread == 0.0, "{fit:?}");
        // The same on a page at 150%, whose zoom is not in the reported size.
        let real = drawer.layout(&run, 14.144 * 1.5).unwrap();
        (run.rect.width, run.rect.height) = (real.widths[0].ceil() as u32, 32);
        let drawn = drawer.draw(&run, 1.5).unwrap();
        let picture = cut(&drawer.picture(&real, &run.rect, drawn.baseline).unwrap(), 0, 0..0);
        let verdict = check_run(&picture, &run, &drawn, || drawer.draw_resized(&run, &drawn));
        assert!(verdict.fit.is_some_and(|f| (f.size_px - 21.216).abs() < 0.12), "{verdict:?}");
    }

    #[test]
    fn letters_in_colour_are_not_drawn() {
        let mut drawer = TextDrawer::new().unwrap();
        // Segoe UI has no emoji: DirectWrite takes the one of another font.
        let text = "Well done \u{1F600}";
        let run = run(text, FONT, natural(&drawer, text));
        assert_eq!(drawer.draw(&run, 1.0), Err(NotDrawn::Colour));
        // Nor at the zoomed size, should one ever get there.
        let (mut plain, _) = passed(&drawer, "Well done", natural(&drawer, "Well done"), 0);
        plain.run.text = text.into();
        assert!(drawer.place(&[plain], 10.0).runs.is_empty());
    }

    // ── At the zoomed size ───────────────────────────────────────────────────

    /// The placed run at `scale` as a coverage of its rectangle in output pixels, each glyph put on
    /// the nearest pixel.
    fn large(placed: &Placed, scale: usize) -> Coverage {
        let run = &placed.runs[0];
        let (width, height) = (run.rect.width as usize * scale, run.rect.height as usize * scale);
        let mut values = vec![0.0f32; width * height];
        for glyph in &run.glyphs {
            let mask = &placed.masks[glyph.mask];
            let (left, top) = ((glyph.x * scale as f32).round() as i32, (glyph.y * scale as f32).round() as i32);
            for (i, v) in mask.data.iter().enumerate() {
                let (x, y) = (left + (i as u32 % mask.width) as i32, top + (i as u32 / mask.width) as i32);
                if (0..width as i32).contains(&x) && (0..height as i32).contains(&y) {
                    let at = &mut values[y as usize * width + x as usize];
                    *at = at.max(f32::from(*v) / 255.0);
                }
            }
        }
        Coverage { width, height, values }
    }

    /// `large` made small again: the mean of each `scale` x `scale` square.
    fn small(large: &Coverage, scale: usize) -> Coverage {
        let (width, height) = (large.width / scale, large.height / scale);
        let mean = |at: usize| {
            let (x, y) = (at % width * scale, at / width * scale);
            let square = (y..y + scale).flat_map(|y| (x..x + scale).map(move |x| large.values[y * large.width + x]));
            square.sum::<f32>() / (scale * scale) as f32
        };
        Coverage { width, height, values: (0..width * height).map(mean).collect() }
    }

    #[test]
    fn what_is_drawn_large_is_what_was_checked_small() {
        let mut drawer = TextDrawer::new().unwrap();
        // A few pixels wider than the text is, so that it is spread, and one pixel lower. The second
        // is Hebrew, from right to left; at 1x its long bars are fitted to the rows of pixels.
        let hebrew = "\u{5E9}\u{5DC}\u{5D5}\u{5DD} \u{5E2}\u{5D5}\u{5DC}\u{5DD}";
        for (text, least) in [("The quick brown fox", 0.95), (hebrew, 0.85)] {
            let (run, drawn) = passed(&drawer, text, natural(&drawer, text) + 4, 1);
            assert_eq!(run.fit.shift, (0, 1));
            let placed = drawer.place(std::slice::from_ref(&run), 10.0);
            assert_eq!((placed.runs[0].rect, placed.runs[0].background), (run.run.rect, [255; 3]));
            let small = small(&large(&placed, 10), 10);
            let again = check(&cut(&small, 0, 0..0), [0; 3], &drawn, false);
            assert_eq!(again.fit.map(|f| f.shift), Some((0, 1)), "{again:?}");
            assert!(again.score.unwrap() > least, "{again:?}");
        }
    }

    #[test]
    fn stems_are_solid_and_as_wide_as_each_other() {
        let mut drawer = TextDrawer::new().unwrap();
        let (run, _) = passed(&drawer, "HHHH", natural(&drawer, "HHHH"), 0);
        let placed = drawer.place(&[run], 10.0);
        // One mask for four letters.
        assert_eq!((placed.masks.len(), placed.runs[0].glyphs.len()), (1, 4));
        let mask = &placed.masks[0];
        // Well above the crossbar: two stems, each solid between edges at most a pixel wide.
        let row = &mask.data[(mask.height / 4 * mask.width) as usize..][..mask.width as usize];
        let stems: Vec<&[u8]> = row.split(|v| *v == 0).filter(|s| !s.is_empty()).collect();
        assert_eq!(stems.len(), 2, "{row:?}");
        let ink = |stem: &[u8]| stem.iter().map(|v| f32::from(*v) / 255.0).sum::<f32>();
        assert!((ink(stems[0]) - ink(stems[1])).abs() < 0.3, "{} {}", ink(stems[0]), ink(stems[1]));
        for stem in stems {
            assert!(stem.len() >= 10 && stem[1..stem.len() - 1].iter().all(|v| *v == 255), "{stem:?}");
        }
    }

    #[test]
    fn a_mask_is_made_once_for_a_font_glyph_and_size() {
        let mut drawer = TextDrawer::new().unwrap();
        let of = |drawer: &TextDrawer, text| passed(drawer, text, natural(drawer, text), 0).0;
        let runs = [of(&drawer, "noon"), of(&drawer, "on no")];
        let first = drawer.place(&runs, 10.0);
        assert_eq!((first.runs.len(), first.masks.len()), (2, 2));
        // The space between the words is no glyph to draw.
        assert_eq!(first.runs[1].glyphs.len(), 4);
        // Used again by the next call, but not at another size.
        let again = drawer.place(&runs, 10.0);
        assert!(again.masks.iter().all(|m| first.masks.iter().any(|f| Arc::ptr_eq(f, m))));
        let larger = drawer.place(&runs, 11.0);
        assert!(larger.masks.iter().all(|m| first.masks.iter().all(|f| !Arc::ptr_eq(f, m))));
        // Those no longer used are let go.
        drawer.place(&[], 11.0);
        assert!(drawer.masks.is_empty());
    }

    #[test]
    fn a_letter_the_font_does_not_have_comes_from_another() {
        let mut drawer = TextDrawer::new().unwrap();
        // Two Chinese characters, which Segoe UI does not have, with Latin letters around them.
        let text = "ab \u{4E2D}\u{6587} ab";
        let (run, drawn) = passed(&drawer, text, natural(&drawer, text), 0);
        let placed = drawer.place(&[run], 10.0);
        assert_eq!((placed.runs[0].glyphs.len(), placed.masks.len()), (6, 4));
        let small = small(&large(&placed, 10), 10);
        assert!(check(&cut(&small, 0, 0..0), [0; 3], &drawn, false).score.unwrap() > 0.95);
    }

    #[test]
    fn the_underline_goes_where_the_check_found_it() {
        let mut drawer = TextDrawer::new().unwrap();
        let mut link = run("Privacy policy", FONT, natural(&drawer, "Privacy policy"));
        link.underline = true;
        let drawn = draw(&drawer, &link);
        let from = drawn.baseline as usize + 2;
        let rect = link.rect;
        let link = checked(link, &drawn, &cut(&drawn.coverage, 0, from..from + 1));
        let line = drawer.place(&[link], 10.0).runs[0].underline.unwrap();
        assert_eq!(line, ScreenRect { top: rect.top + from as i32, height: 1, ..rect });
    }

    #[test]
    fn masks_are_grey_at_every_size() {
        let mut drawer = TextDrawer::new().unwrap();
        let text = "Saxophone";
        let (run, _) = passed(&drawer, text, natural(&drawer, text), 0);
        // 16 px letters at 2x to 20x, and a heading.
        for scale in [2.0, 10.0, 20.0, 60.0] {
            let placed = drawer.place(std::slice::from_ref(&run), scale);
            assert_eq!(placed.runs.len(), 1, "{scale}");
            let mut levels: Vec<u8> = placed.masks.iter().flat_map(|m| m.data.iter().copied()).collect();
            levels.sort_unstable();
            levels.dedup();
            assert!(levels.len() > 10 && levels.contains(&255), "{scale}: {levels:?}");
        }
    }

    #[test]
    fn a_run_with_a_letter_too_large_to_draw_is_left_out() {
        let mut drawer = TextDrawer::new().unwrap();
        // DirectWrite gives nothing for an "S" 1600 px high, but does draw the full stop.
        let (run, _) = passed(&drawer, "S.", natural(&drawer, "S."), 0);
        assert_eq!(drawer.place(std::slice::from_ref(&run), 20.0).runs.len(), 1);
        assert!(drawer.place(&[run], 100.0).runs.is_empty());
    }
}
