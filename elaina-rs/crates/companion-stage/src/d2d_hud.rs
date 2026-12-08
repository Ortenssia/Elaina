//! Zero-WebView2 native Direct2D 1.1 + DirectWrite + `resvg` SVG-bitmap HUD renderer
//! sharing the D3D11 DXGI swapchain backbuffer. Reuses a single solid brush, cached
//! stroke styles, cached private DirectWrite font collection (`ZCOOL XiaoWei`,
//! `LXGW WenKai`, `Cinzel Decorative`), and pre-rasterized HiDPI SVG bitmaps so
//! active HUD rendering stays near ~1.5-2% CPU and ~95-115 MB total memory.

use crate::hud::{HudHit, HudLayout, HudState, RectF, QUICK_MOODS};
use crate::svg_assets::{rasterize_all_svg_assets, SvgAssetId};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::path::Path;
use windows::core::{Interface, HSTRING};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_DASH, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory5, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface, IDXGISwapChain1};
use windows_numerics::Vector2;

fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn d2d_rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

struct CachedFormats {
    dpi_scale: f32,
    display_speaker: IDWriteTextFormat,
    display_crest: IDWriteTextFormat,
    display_row: IDWriteTextFormat,
    display_small_center: IDWriteTextFormat,
    display_ribbon: IDWriteTextFormat,
    display_ribbon_center: IDWriteTextFormat,
    grimoire_epigraph: IDWriteTextFormat,
    grimoire_value: IDWriteTextFormat,
    serif_body: IDWriteTextFormat,
    serif_jp_italic: IDWriteTextFormat,
    serif_sub: IDWriteTextFormat,
    serif_input: IDWriteTextFormat,
    mono_small: IDWriteTextFormat,
    mono_right: IDWriteTextFormat,
}

pub struct D2DHudRenderer {
    _factory: ID2D1Factory1,
    _device: ID2D1Device,
    context: ID2D1DeviceContext,
    dwrite: IDWriteFactory5,
    font_collection: Option<IDWriteFontCollection>,
    display_family: String,
    serif_family: String,
    grimoire_family: String,
    target_bitmap: Option<ID2D1Bitmap1>,
    brush: ID2D1SolidColorBrush,
    dashed_stroke: ID2D1StrokeStyle,
    sprites: HashMap<SvgAssetId, ID2D1Bitmap1>,
    sprite_dpi: f32,
    formats: CachedFormats,
}

impl D2DHudRenderer {
    pub fn new(
        dxgi_device: &IDXGIDevice,
        swap_chain: &IDXGISwapChain1,
        project_root: Option<&Path>,
        dpi_scale: f32,
    ) -> Result<Self, String> {
        let factory: ID2D1Factory1 = unsafe {
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?
        };
        let device = unsafe {
            factory
                .CreateDevice(dxgi_device)
                .map_err(|e| format!("ID2D1Factory1::CreateDevice failed: {e}"))?
        };
        let context = unsafe {
            device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("ID2D1Device::CreateDeviceContext failed: {e}"))?
        };
        unsafe {
            context.SetDpi(96.0, 96.0);
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }

        let dwrite: IDWriteFactory5 = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?
        };

        let (font_collection, display_family, serif_family, grimoire_family) =
            load_bundled_fonts(&dwrite, project_root);

        let brush = unsafe {
            context
                .CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?
        };

        let dashed_stroke = unsafe {
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                dashStyle: D2D1_DASH_STYLE_DASH,
                ..Default::default()
            };
            ID2D1Factory::CreateStrokeStyle(&factory, &props, None)
                .map_err(|e| format!("CreateStrokeStyle failed: {e}"))?
        };

        let formats = build_cached_formats(
            &dwrite,
            font_collection.as_ref(),
            &display_family,
            &serif_family,
            &grimoire_family,
            dpi_scale,
        )?;

        let mut renderer = Self {
            _factory: factory,
            _device: device,
            context,
            dwrite,
            font_collection,
            display_family,
            serif_family,
            grimoire_family,
            target_bitmap: None,
            brush,
            dashed_stroke,
            sprites: HashMap::new(),
            sprite_dpi: 0.0,
            formats,
        };
        renderer.rebind_backbuffer(swap_chain)?;
        renderer.ensure_scale_resources(dpi_scale)?;
        Ok(renderer)
    }

    pub fn release_backbuffer(&mut self) {
        unsafe {
            self.context.SetTarget(None);
        }
        self.target_bitmap = None;
    }

    pub fn rebind_backbuffer(&mut self, swap_chain: &IDXGISwapChain1) -> Result<(), String> {
        self.release_backbuffer();
        let surface: IDXGISurface = unsafe {
            swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("D2D GetBuffer(0) failed: {e}"))?
        };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: ManuallyDrop::new(None),
        };
        let target = unsafe {
            self.context
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?
        };
        unsafe {
            self.context.SetTarget(&target);
        }
        self.target_bitmap = Some(target);
        Ok(())
    }

    pub fn ensure_scale_resources(&mut self, dpi_scale: f32) -> Result<(), String> {
        let s = dpi_scale.clamp(1.0, 3.0);
        if (self.sprite_dpi - s).abs() > 0.05 || self.sprites.is_empty() {
            let rasterized = rasterize_all_svg_assets(s)?;
            self.sprites.clear();
            for item in rasterized {
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    colorContext: ManuallyDrop::new(None),
                };
                let bmp = unsafe {
                    self.context
                        .CreateBitmap(
                            D2D_SIZE_U {
                                width: item.width,
                                height: item.height,
                            },
                            Some(item.bgra.as_ptr() as *const _),
                            item.width * 4,
                            &props,
                        )
                        .map_err(|e| format!("D2D CreateBitmap({:?}) failed: {e}", item.id))?
                };
                self.sprites.insert(item.id, bmp);
            }
            self.sprite_dpi = s;
        }
        if (self.formats.dpi_scale - s).abs() > 0.05 {
            self.formats = build_cached_formats(
                &self.dwrite,
                self.font_collection.as_ref(),
                &self.display_family,
                &self.serif_family,
                &self.grimoire_family,
                s,
            )?;
        }
        Ok(())
    }

    fn set_color(&self, color: D2D1_COLOR_F) {
        unsafe {
            self.brush.SetColor(&color);
        }
    }

    fn fill_rr(&self, rect: RectF, radius: f32, color: D2D1_COLOR_F) {
        self.set_color(color);
        unsafe {
            self.context
                .FillRoundedRectangle(&d2d_rounded(rect, radius), &self.brush);
        }
    }

    fn stroke_rr(&self, rect: RectF, radius: f32, width: f32, color: D2D1_COLOR_F) {
        self.set_color(color);
        unsafe {
            self.context
                .DrawRoundedRectangle(&d2d_rounded(rect, radius), &self.brush, width, None);
        }
    }

    fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: D2D1_COLOR_F) {
        self.set_color(color);
        let el = D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.context.FillEllipse(&el, &self.brush);
        }
    }

    fn stroke_circle(
        &self,
        cx: f32,
        cy: f32,
        r: f32,
        width: f32,
        color: D2D1_COLOR_F,
        dashed: bool,
    ) {
        self.set_color(color);
        let el = D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.context.DrawEllipse(
                &el,
                &self.brush,
                width,
                if dashed { Some(&self.dashed_stroke) } else { None },
            );
        }
    }

    fn draw_line(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: D2D1_COLOR_F) {
        self.set_color(color);
        unsafe {
            self.context.DrawLine(
                Vector2 { X: x0, Y: y0 },
                Vector2 { X: x1, Y: y1 },
                &self.brush,
                width,
                None,
            );
        }
    }

    fn draw_svg(&self, id: SvgAssetId, rect: RectF, opacity: f32) {
        if let Some(bmp) = self.sprites.get(&id) {
            unsafe {
                self.context.DrawBitmap(
                    bmp,
                    Some(&d2d_rect(rect)),
                    opacity,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
        }
    }

    fn draw_svg_centered(&self, id: SvgAssetId, container: RectF, w: f32, h: f32, opacity: f32) {
        let r = RectF::new(
            container.x + (container.w - w) * 0.5,
            container.y + (container.h - h) * 0.5,
            w,
            h,
        );
        self.draw_svg(id, r, opacity);
    }

    fn draw_text(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        self.set_color(color);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.context.DrawText(
                &wide,
                fmt,
                &d2d_rect(rect),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Draw the signature velvet-plum Wandering Witch card frame with subtle drop shadow,
    /// soft lapis upper-left aura, recessed inner hairline, and 4 Victorian corner scrollwork SVGs.
    fn draw_velvet_filigree_card(&self, rect: RectF, radius: f32, corner_sz: f32, s: f32) {
        // Layered soft shadow (zero Gaussian blur overhead)
        self.fill_rr(
            RectF::new(rect.x, rect.y + 4.0 * s, rect.w, rect.h),
            radius + 1.0 * s,
            rgba(6, 4, 12, 0.34),
        );
        // Main deep velvet plum surface
        self.fill_rr(rect, radius, rgba(25, 20, 35, 0.95));
        // Subtle lapis-violet ambient upper-left bloom (clipped to card interior)
        unsafe {
            self.context.PushAxisAlignedClip(
                &d2d_rect(rect.inset(2.0 * s)),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        self.fill_circle(
            rect.x + rect.w * 0.16,
            rect.y + rect.h * 0.08,
            rect.w * 0.42,
            rgba(77, 81, 147, 0.14),
        );
        unsafe {
            self.context.PopAxisAlignedClip();
        }
        // Outer antique-gold hairline & recessed inner hairline
        self.stroke_rr(rect, radius, 1.05 * s, rgba(196, 162, 101, 0.46));
        self.stroke_rr(
            rect.inset(4.0 * s),
            (radius - 3.5 * s).max(4.0 * s),
            0.85 * s,
            rgba(223, 192, 134, 0.19),
        );
        // Four crisp resvg Victorian corner scrollwork ornaments
        let pad = 4.5 * s;
        self.draw_svg(
            SvgAssetId::CornerScrollTL,
            RectF::new(rect.x + pad, rect.y + pad, corner_sz, corner_sz),
            0.96,
        );
        self.draw_svg(
            SvgAssetId::CornerScrollTR,
            RectF::new(rect.right() - pad - corner_sz, rect.y + pad, corner_sz, corner_sz),
            0.92,
        );
        self.draw_svg(
            SvgAssetId::CornerScrollBL,
            RectF::new(rect.x + pad, rect.bottom() - pad - corner_sz, corner_sz, corner_sz),
            0.92,
        );
        self.draw_svg(
            SvgAssetId::CornerScrollBR,
            RectF::new(
                rect.right() - pad - corner_sz,
                rect.bottom() - pad - corner_sz,
                corner_sz,
                corner_sz,
            ),
            0.88,
        );
    }

    pub fn render(&mut self, hud: &HudState, layout: &HudLayout) -> Result<(), String> {
        if !hud.any_hud_visible() {
            return Ok(());
        }
        self.ensure_scale_resources(layout.scale)?;
        if self.target_bitmap.is_none() {
            return Ok(());
        }

        let s = layout.scale;
        unsafe {
            self.context.BeginDraw();
        }

        // 1. SpeechBubble (yielded cleanly whenever brooch folio is open)
        if hud.bubble_effectively_visible() {
            self.draw_speech_bubble(hud, layout, s);
        }

        // 2. ChatPanel Input Bar
        if hud.chat_open {
            self.draw_chat_panel(hud, layout, s);
        }

        // 3. Top Gilded Bookmark Ribbon + optional Telemetry Popover
        if hud.header_visible() {
            self.draw_header_ribbon(hud, layout, s);
            if hud.telemetry_visible() {
                self.draw_telemetry_popover(hud, layout, s);
            }
        }

        // 4. Highest z-order: Star-Brooch Medallion + Grimoire Command Folio + Wardrobe Drawer
        if hud.controls_visible() {
            if hud.brooch_open {
                self.draw_grimoire_folio(hud, layout, s);
                if hud.settings_drawer_open {
                    self.draw_wardrobe_drawer(hud, layout, s);
                }
            }
            self.draw_brooch_medallion(hud, layout, s);
        }

        unsafe {
            self.context
                .EndDraw(None, None)
                .map_err(|e| format!("D2D EndDraw failed: {e}"))?;
        }
        Ok(())
    }

    fn draw_speech_bubble(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.bubble_rect;
        self.draw_velvet_filigree_card(r, 18.0 * s, 26.0 * s, s);

        // Top & bottom lace-arch center flourishes
        let top_w = (176.0 * s).min(r.w - 64.0 * s);
        self.draw_svg(
            SvgAssetId::TopLaceArch,
            RectF::new(r.x + (r.w - top_w) * 0.5, r.y + 2.0 * s, top_w, 12.0 * s),
            0.96,
        );
        let bot_w = (156.0 * s).min(r.w - 64.0 * s);
        self.draw_svg(
            SvgAssetId::BottomLaceFlourish,
            RectF::new(
                r.x + (r.w - bot_w) * 0.5,
                r.bottom() - 12.0 * s,
                bot_w,
                10.0 * s,
            ),
            0.94,
        );

        // Left vertical Crescent & Star-Track filigree
        let track_h = (r.h - 38.0 * s).max(60.0 * s);
        self.draw_svg(
            SvgAssetId::LeftCrescentTrack,
            RectF::new(r.x + 8.0 * s, r.y + 19.0 * s, 16.0 * s, track_h),
            0.96,
        );

        // Speaker header: 伊蕾娜 + optional mauve mood seal + fold button
        let content_x = r.x + 32.0 * s;
        let content_w = r.w - 50.0 * s;
        self.draw_text(
            "伊蕾娜",
            &self.formats.display_speaker,
            RectF::new(content_x, r.y + 13.0 * s, 74.0 * s, 22.0 * s),
            rgba(230, 201, 143, 1.0),
        );

        if !hud.action_badge.is_empty() {
            let badge_r = RectF::new(content_x + 56.0 * s, r.y + 15.0 * s, 54.0 * s, 18.0 * s);
            self.fill_rr(badge_r, 9.0 * s, rgba(142, 82, 107, 0.36));
            self.stroke_rr(badge_r, 9.0 * s, 0.9 * s, rgba(223, 192, 134, 0.42));
            self.draw_text(
                &hud.action_badge,
                &self.formats.display_small_center,
                badge_r,
                rgba(245, 240, 232, 0.96),
            );
        }

        // Fold button
        let close_r = layout.bubble_close_rect;
        if hud.hovered_hit == HudHit::BubbleClose {
            self.fill_circle(
                close_r.x + close_r.w * 0.5,
                close_r.y + close_r.h * 0.5,
                close_r.w * 0.5,
                rgba(196, 162, 101, 0.22),
            );
            self.stroke_circle(
                close_r.x + close_r.w * 0.5,
                close_r.y + close_r.h * 0.5,
                close_r.w * 0.5,
                0.9 * s,
                rgba(223, 192, 134, 0.48),
                false,
            );
        }
        self.draw_svg_centered(SvgAssetId::IconBubbleMin, close_r, 13.0 * s, 13.0 * s, 0.88);

        // Ornamental lace divider under header
        self.draw_svg(
            SvgAssetId::HeaderLaceDivider,
            RectF::new(content_x, r.y + 39.0 * s, content_w, 7.0 * s),
            0.94,
        );

        let mut text_y = r.y + 50.0 * s;
        if !hud.bubble_jp.is_empty() {
            let jp_h = 48.0 * s;
            self.draw_text(
                &hud.bubble_jp,
                &self.formats.serif_jp_italic,
                RectF::new(content_x, text_y, content_w, jp_h),
                rgba(215, 207, 227, 0.84),
            );
            text_y += jp_h + 6.0 * s;
        }

        let zh_rect = RectF::new(
            content_x,
            text_y - hud.bubble_scroll_px,
            content_w,
            (r.bottom() - 16.0 * s - text_y).max(24.0 * s) + hud.bubble_scroll_px,
        );
        unsafe {
            self.context.PushAxisAlignedClip(
                &d2d_rect(RectF::new(
                    content_x,
                    text_y,
                    content_w,
                    (r.bottom() - 16.0 * s - text_y).max(24.0 * s),
                )),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        self.draw_text(
            hud.revealed_zh(),
            &self.formats.serif_body,
            zh_rect,
            rgba(246, 241, 231, 0.99),
        );
        unsafe {
            self.context.PopAxisAlignedClip();
        }
    }

    fn draw_brooch_medallion(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.brooch_rect;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let rad = r.w * 0.5;
        let hovered = hud.hovered_hit == HudHit::Brooch;

        // Soft ambient halo
        if hud.brooch_open {
            self.fill_circle(cx, cy, rad + 4.0 * s, rgba(124, 194, 240, 0.18));
            self.stroke_circle(cx, cy, rad + 2.0 * s, 1.6 * s, rgba(223, 192, 134, 0.38), false);
        } else if hovered {
            self.fill_circle(cx, cy, rad + 3.0 * s, rgba(223, 192, 134, 0.16));
        }

        // Shadow + medallion body
        self.fill_circle(cx, cy + 2.5 * s, rad, rgba(6, 4, 12, 0.42));
        self.fill_circle(
            cx,
            cy,
            rad,
            if hud.brooch_open {
                rgba(42, 34, 56, 0.97)
            } else if hovered {
                rgba(46, 38, 60, 0.96)
            } else {
                rgba(32, 27, 42, 0.95)
            },
        );
        self.stroke_circle(
            cx,
            cy,
            rad,
            1.2 * s,
            if hud.brooch_open || hovered {
                rgba(230, 201, 143, 0.96)
            } else {
                rgba(196, 162, 101, 0.78)
            },
            false,
        );
        // Inner engraved hair-ring
        self.stroke_circle(cx, cy, rad - 3.2 * s, 0.8 * s, rgba(223, 192, 134, 0.28), false);

        // Authentic Elaina Witch Brooch SVG
        self.draw_svg_centered(SvgAssetId::BroochMedallion, r, 28.0 * s, 28.0 * s, 1.0);

        // Layout edit mode dashed drag ring + top floating pill (never overlaps medallion)
        if hud.edit_mode {
            self.stroke_circle(cx, cy, rad + 5.5 * s, 1.4 * s, rgba(223, 192, 134, 0.92), true);
            let pill = RectF::new(cx - 52.0 * s, r.y - 24.0 * s, 104.0 * s, 18.0 * s);
            self.fill_rr(pill, 9.0 * s, rgba(29, 24, 38, 0.96));
            self.stroke_rr(pill, 9.0 * s, 0.9 * s, rgba(223, 192, 134, 0.68));
            self.draw_text(
                "✦ 星辰胸针 · 拖动",
                &self.formats.display_small_center,
                pill,
                rgba(242, 217, 162, 1.0),
            );
        }
    }

    fn draw_grimoire_folio(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        // Connecting brass+lapis bridge filament
        if layout.bridge_rect.w > 2.0 {
            self.draw_svg_centered(
                SvgAssetId::BridgeFilament,
                layout.bridge_rect,
                layout.bridge_rect.w.min(18.0 * s),
                14.0 * s,
                0.96,
            );
        }

        let r = layout.folio_rect;
        self.draw_velvet_filigree_card(r, 18.0 * s, 21.0 * s, s);

        // Crest Header: ── 旅途随行 ── / LA SORCIÈRE DE CENDRE
        let cx = r.x + r.w * 0.5;
        self.draw_line(
            cx - 58.0 * s,
            r.y + 19.0 * s,
            cx - 38.0 * s,
            r.y + 19.0 * s,
            0.85 * s,
            rgba(223, 192, 134, 0.58),
        );
        self.draw_line(
            cx + 38.0 * s,
            r.y + 19.0 * s,
            cx + 58.0 * s,
            r.y + 19.0 * s,
            0.85 * s,
            rgba(223, 192, 134, 0.58),
        );
        self.draw_text(
            "旅途随行",
            &self.formats.display_crest,
            RectF::new(r.x + 12.0 * s, r.y + 10.0 * s, r.w - 24.0 * s, 18.0 * s),
            rgba(230, 201, 143, 1.0),
        );
        self.draw_text(
            "LA SORCIÈRE DE CENDRE",
            &self.formats.grimoire_epigraph,
            RectF::new(r.x + 10.0 * s, r.y + 27.0 * s, r.w - 20.0 * s, 13.0 * s),
            rgba(207, 200, 219, 0.58),
        );

        // 5 Primary Actions
        let rows: [(HudHit, &str, &str, SvgAssetId, bool, D2D1_COLOR_F); 5] = [
            (
                HudHit::FolioMic,
                if hud.mic_active { "聆听中" } else { "语音聆听" },
                if hud.mic_active { "魔力共鸣收音" } else { "轻唤低语传声" },
                if hud.mic_active {
                    SvgAssetId::IconResonanceChimeActive
                } else {
                    SvgAssetId::IconResonanceChime
                },
                hud.mic_active,
                rgba(224, 107, 122, 1.0),
            ),
            (
                HudHit::FolioChat,
                "文字对话",
                "落墨缄书传信",
                if hud.chat_open {
                    SvgAssetId::IconQuillLetterActive
                } else {
                    SvgAssetId::IconQuillLetter
                },
                hud.chat_open,
                rgba(124, 194, 240, 1.0),
            ),
            (
                HudHit::FolioHandbook,
                "旅途手记",
                "见闻册与羁绊",
                SvgAssetId::IconTravelGrimoire,
                false,
                rgba(223, 192, 134, 1.0),
            ),
            (
                HudHit::FolioTheater,
                "妮可冒险谭",
                "绘卷剧场物语",
                if hud.theater_open {
                    SvgAssetId::IconStarChronicleActive
                } else {
                    SvgAssetId::IconStarChronicle
                },
                hud.theater_open,
                rgba(223, 192, 134, 1.0),
            ),
            (
                HudHit::FolioDesktop,
                "看看桌面",
                "琉璃窥镜观景",
                SvgAssetId::IconLapisMonocle,
                false,
                rgba(124, 194, 240, 1.0),
            ),
        ];

        for (i, (hit, title, sub, icon, active, dot_col)) in rows.iter().enumerate() {
            let row = layout.folio_rows[i];
            let hovered = hud.hovered_hit == *hit;
            if *active {
                let bg = if *hit == HudHit::FolioMic {
                    rgba(158, 59, 73, 0.28)
                } else {
                    rgba(196, 162, 101, 0.20)
                };
                self.fill_rr(row, 11.0 * s, bg);
                self.stroke_rr(row, 11.0 * s, 0.95 * s, rgba(223, 192, 134, 0.48));
            } else if hovered {
                self.fill_rr(row, 11.0 * s, rgba(196, 162, 101, 0.14));
                self.stroke_rr(row, 11.0 * s, 0.9 * s, rgba(196, 162, 101, 0.36));
            }

            // Icon medallion circle
            let ic_cx = row.x + 20.0 * s;
            let ic_cy = row.y + row.h * 0.5;
            let ic_rad = 12.5 * s;
            self.fill_circle(ic_cx, ic_cy, ic_rad, rgba(39, 32, 50, 0.82));
            self.stroke_circle(
                ic_cx,
                ic_cy,
                ic_rad,
                0.85 * s,
                if *active || hovered {
                    rgba(223, 192, 134, 0.56)
                } else {
                    rgba(196, 162, 101, 0.24)
                },
                false,
            );
            self.draw_svg(
                *icon,
                RectF::new(ic_cx - 9.0 * s, ic_cy - 9.0 * s, 18.0 * s, 18.0 * s),
                1.0,
            );

            // Literary display title + serif subtitle
            let tx = row.x + 41.0 * s;
            let tw = row.w - 58.0 * s;
            self.draw_text(
                title,
                &self.formats.display_row,
                RectF::new(tx, row.y + 4.5 * s, tw, 19.0 * s),
                rgba(246, 241, 231, 0.99),
            );
            self.draw_text(
                sub,
                &self.formats.serif_sub,
                RectF::new(tx, row.y + 22.5 * s, tw, 15.0 * s),
                rgba(190, 182, 204, 0.72),
            );

            // Trailing active jewel or hover diamond
            if *active {
                self.fill_circle(row.right() - 12.0 * s, ic_cy, 3.2 * s, *dot_col);
            } else if hovered {
                self.draw_text(
                    "◆",
                    &self.formats.display_small_center,
                    RectF::new(row.right() - 20.0 * s, ic_cy - 7.0 * s, 14.0 * s, 14.0 * s),
                    rgba(223, 192, 134, 0.85),
                );
            }
        }

        // Ornamental Folio Divider
        let div_y = layout.folio_rows[4].bottom() + 4.0 * s;
        self.draw_svg(
            SvgAssetId::FolioDivider,
            RectF::new(r.x + 12.0 * s, div_y, r.w - 24.0 * s, 10.0 * s),
            0.94,
        );

        // 3 Ritual Medallion Tiles (朗读 / 闭眼 / 设定)
        let rituals: [(HudHit, &str, SvgAssetId, bool, D2D1_COLOR_F, D2D1_COLOR_F); 3] = [
            (
                HudHit::RitualVoice,
                if hud.voice_enabled { "朗读" } else { "静音" },
                if hud.voice_enabled {
                    SvgAssetId::IconStarBellOn
                } else {
                    SvgAssetId::IconStarBellMuted
                },
                hud.voice_enabled,
                rgba(59, 102, 184, 0.30),
                rgba(124, 194, 240, 0.48),
            ),
            (
                HudHit::RitualCloseEyes,
                if hud.close_eyes { "闭眼中" } else { "闭眼" },
                if hud.close_eyes {
                    SvgAssetId::IconCrescentSlumberActive
                } else {
                    SvgAssetId::IconCrescentSlumber
                },
                hud.close_eyes,
                rgba(158, 59, 73, 0.30),
                rgba(224, 122, 136, 0.50),
            ),
            (
                HudHit::RitualSettings,
                "设定",
                SvgAssetId::IconAstrolabeCompass,
                hud.settings_drawer_open,
                rgba(196, 162, 101, 0.22),
                rgba(223, 192, 134, 0.62),
            ),
        ];

        for (i, (hit, label, icon, active, active_bg, active_border)) in rituals.iter().enumerate() {
            let tile = layout.ritual_tiles[i];
            let hovered = hud.hovered_hit == *hit;
            let bg = if *active {
                *active_bg
            } else if hovered {
                rgba(196, 162, 101, 0.16)
            } else {
                rgba(37, 31, 48, 0.62)
            };
            let border = if *active {
                *active_border
            } else if hovered {
                rgba(223, 192, 134, 0.52)
            } else {
                rgba(196, 162, 101, 0.20)
            };
            self.fill_rr(tile, 11.0 * s, bg);
            self.stroke_rr(tile, 11.0 * s, 0.95 * s, border);
            self.draw_svg(
                *icon,
                RectF::new(
                    tile.x + (tile.w - 16.0 * s) * 0.5,
                    tile.y + 7.0 * s,
                    16.0 * s,
                    16.0 * s,
                ),
                1.0,
            );
            let txt_col = if *active {
                rgba(246, 241, 231, 1.0)
            } else if i == 2 {
                rgba(230, 201, 143, 0.96)
            } else {
                rgba(207, 200, 219, 0.90)
            };
            self.draw_text(
                label,
                &self.formats.display_small_center,
                RectF::new(tile.x, tile.y + 26.0 * s, tile.w, 18.0 * s),
                txt_col,
            );
        }

        // 2A Integrated Window Controls Filigree Footer
        let foot_y = r.bottom() - 42.0 * s;
        self.draw_line(
            r.x + 12.0 * s,
            foot_y,
            r.right() - 12.0 * s,
            foot_y,
            0.85 * s,
            rgba(196, 162, 101, 0.24),
        );
        self.draw_text(
            "✦ 视窗",
            &self.formats.display_ribbon,
            RectF::new(r.x + 15.0 * s, foot_y + 9.0 * s, 68.0 * s, 20.0 * s),
            rgba(201, 181, 140, 0.84),
        );

        let win_specs: [(HudHit, SvgAssetId, bool); 3] = [
            (HudHit::WinMinimize, SvgAssetId::IconWinMin, false),
            (
                HudHit::WinMaximize,
                if hud.is_maximized {
                    SvgAssetId::IconWinRestore
                } else {
                    SvgAssetId::IconWinMax
                },
                false,
            ),
            (HudHit::WinClose, SvgAssetId::IconWinClose, true),
        ];

        for (i, (hit, icon, is_close)) in win_specs.iter().enumerate() {
            let b = layout.win_buttons[i];
            let hovered = hud.hovered_hit == *hit;
            let cx = b.x + b.w * 0.5;
            let cy = b.y + b.h * 0.5;
            let rad = b.w * 0.5;
            self.fill_circle(
                cx,
                cy,
                rad,
                if hovered {
                    if *is_close {
                        rgba(158, 59, 73, 0.42)
                    } else {
                        rgba(196, 162, 101, 0.22)
                    }
                } else {
                    rgba(36, 30, 46, 0.78)
                },
            );
            self.stroke_circle(
                cx,
                cy,
                rad,
                0.85 * s,
                if hovered {
                    if *is_close {
                        rgba(200, 100, 116, 0.68)
                    } else {
                        rgba(223, 192, 134, 0.68)
                    }
                } else {
                    rgba(196, 162, 101, 0.26)
                },
                false,
            );
            self.draw_svg_centered(*icon, b, 15.0 * s, 15.0 * s, 0.96);
        }
    }

    fn draw_wardrobe_drawer(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.wardrobe_rect;
        self.draw_velvet_filigree_card(r, 16.0 * s, 18.0 * s, s);

        self.draw_text(
            "✦ 衣橱换装",
            &self.formats.display_ribbon,
            RectF::new(r.x + 12.0 * s, r.y + 11.0 * s, r.w - 24.0 * s, 18.0 * s),
            rgba(230, 201, 143, 0.96),
        );

        for (i, chip) in layout.outfit_chips.iter().enumerate() {
            let active = i == hud.active_outfit_idx;
            let hovered = hud.hovered_hit == HudHit::WardrobeOutfit(i);
            self.fill_rr(
                *chip,
                8.0 * s,
                if active {
                    rgba(77, 81, 147, 0.46)
                } else if hovered {
                    rgba(196, 162, 101, 0.18)
                } else {
                    rgba(36, 30, 48, 0.72)
                },
            );
            self.stroke_rr(
                *chip,
                8.0 * s,
                0.85 * s,
                if active {
                    rgba(124, 194, 240, 0.62)
                } else if hovered {
                    rgba(223, 192, 134, 0.52)
                } else {
                    rgba(196, 162, 101, 0.22)
                },
            );
            let name = hud.outfit_names.get(i).map(String::as_str).unwrap_or("");
            self.draw_text(
                name,
                &self.formats.display_small_center,
                *chip,
                if active {
                    rgba(246, 241, 231, 1.0)
                } else {
                    rgba(214, 206, 224, 0.90)
                },
            );
        }

        if let Some(first_mood) = layout.mood_chips.first() {
            self.draw_text(
                "✦ 心情切换",
                &self.formats.display_ribbon,
                RectF::new(r.x + 12.0 * s, first_mood.y - 21.0 * s, r.w - 24.0 * s, 18.0 * s),
                rgba(230, 201, 143, 0.96),
            );
        }
        for (i, chip) in layout.mood_chips.iter().enumerate() {
            let (mood_key, mood_label) = QUICK_MOODS[i];
            let active = hud.active_mood.eq_ignore_ascii_case(mood_key);
            let hovered = hud.hovered_hit == HudHit::WardrobeMood(i);
            self.fill_rr(
                *chip,
                8.0 * s,
                if active {
                    rgba(142, 82, 107, 0.42)
                } else if hovered {
                    rgba(196, 162, 101, 0.18)
                } else {
                    rgba(36, 30, 48, 0.72)
                },
            );
            self.stroke_rr(
                *chip,
                8.0 * s,
                0.85 * s,
                if active {
                    rgba(223, 192, 134, 0.62)
                } else if hovered {
                    rgba(223, 192, 134, 0.48)
                } else {
                    rgba(196, 162, 101, 0.22)
                },
            );
            self.draw_text(
                mood_label,
                &self.formats.display_small_center,
                *chip,
                if active {
                    rgba(246, 241, 231, 1.0)
                } else {
                    rgba(214, 206, 224, 0.90)
                },
            );
        }
    }

    fn draw_header_ribbon(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.header_rect;
        let rad = r.h * 0.5;
        self.fill_rr(
            RectF::new(r.x, r.y + 3.0 * s, r.w, r.h),
            rad,
            rgba(6, 4, 12, 0.34),
        );
        self.fill_rr(r, rad, rgba(25, 20, 35, 0.95));
        self.stroke_rr(r, rad, 1.0 * s, rgba(196, 162, 101, 0.48));
        self.stroke_rr(r.inset(2.2 * s), rad - 2.0 * s, 0.7 * s, rgba(223, 192, 134, 0.14));

        // Bond ring + 旅程羁绊 69.0
        let ring_cx = r.x + 19.0 * s;
        let ring_cy = r.y + r.h * 0.5;
        self.stroke_circle(ring_cx, ring_cy, 8.5 * s, 1.6 * s, rgba(196, 162, 101, 0.28), false);
        self.stroke_circle(ring_cx, ring_cy, 8.5 * s, 1.6 * s, rgba(223, 192, 134, 0.92), false);
        self.draw_text(
            "★",
            &self.formats.display_small_center,
            RectF::new(ring_cx - 6.0 * s, ring_cy - 6.0 * s, 12.0 * s, 12.0 * s),
            rgba(230, 201, 143, 0.95),
        );

        self.draw_text(
            "旅程羁绊",
            &self.formats.display_ribbon,
            RectF::new(r.x + 33.0 * s, r.y + 6.0 * s, 56.0 * s, 20.0 * s),
            rgba(214, 206, 224, 0.95),
        );
        let bond_str = format!("{:.1}", hud.intimacy);
        self.draw_text(
            &bond_str,
            &self.formats.grimoire_value,
            RectF::new(r.x + 86.0 * s, r.y + 6.5 * s, 34.0 * s, 20.0 * s),
            rgba(230, 201, 143, 1.0),
        );

        // Diamond divider 1
        self.draw_text(
            "◆",
            &self.formats.display_small_center,
            RectF::new(r.x + 121.0 * s, r.y + 9.0 * s, 12.0 * s, 14.0 * s),
            rgba(223, 192, 134, 0.52),
        );

        // Status dot + label (魔力充沛)
        self.fill_circle(r.x + 140.0 * s, ring_cy, 3.2 * s, rgba(138, 211, 173, 1.0));
        self.draw_text(
            &hud.status_label,
            &self.formats.display_ribbon,
            RectF::new(r.x + 148.0 * s, r.y + 6.0 * s, 68.0 * s, 20.0 * s),
            rgba(138, 211, 173, 0.98),
        );

        // Diamond divider 2
        self.draw_text(
            "◆",
            &self.formats.display_small_center,
            RectF::new(layout.header_handbook_rect.x - 12.0 * s, r.y + 9.0 * s, 12.0 * s, 14.0 * s),
            rgba(223, 192, 134, 0.52),
        );

        // [✦ 手记] button
        let hb = layout.header_handbook_rect;
        if hud.hovered_hit == HudHit::HeaderHandbook {
            self.fill_rr(hb, hb.h * 0.5, rgba(142, 82, 107, 0.45));
        }
        self.draw_text(
            "✦ 手记",
            &self.formats.display_ribbon_center,
            hb,
            rgba(230, 201, 143, 1.0),
        );

        // [Compass Rose] Layout edit button
        let lay = layout.header_layout_rect;
        if hud.edit_mode || hud.hovered_hit == HudHit::HeaderLayoutEdit {
            self.fill_circle(
                lay.x + lay.w * 0.5,
                lay.y + lay.h * 0.5,
                lay.w * 0.5,
                if hud.edit_mode {
                    rgba(196, 162, 101, 0.28)
                } else {
                    rgba(196, 162, 101, 0.16)
                },
            );
            if hud.edit_mode {
                self.stroke_circle(
                    lay.x + lay.w * 0.5,
                    lay.y + lay.h * 0.5,
                    lay.w * 0.5,
                    1.0 * s,
                    rgba(223, 192, 134, 0.72),
                    false,
                );
            }
        }
        self.draw_svg_centered(SvgAssetId::IconCompassRose, lay, 14.0 * s, 14.0 * s, 0.95);

        // [Starlight Orbit] Telemetry button
        let tel = layout.header_telemetry_rect;
        if hud.telemetry_pinned || hud.hovered_hit == HudHit::HeaderTelemetry {
            self.fill_circle(
                tel.x + tel.w * 0.5,
                tel.y + tel.h * 0.5,
                tel.w * 0.5,
                rgba(59, 102, 184, 0.30),
            );
            self.stroke_circle(
                tel.x + tel.w * 0.5,
                tel.y + tel.h * 0.5,
                tel.w * 0.5,
                0.9 * s,
                rgba(124, 194, 240, 0.45),
                false,
            );
        }
        self.draw_svg_centered(SvgAssetId::IconStarlightOrbit, tel, 14.0 * s, 14.0 * s, 0.96);
    }

    fn draw_telemetry_popover(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.telemetry_popover_rect;
        self.fill_rr(r, 14.0 * s, rgba(25, 20, 35, 0.97));
        self.stroke_rr(r, 14.0 * s, 1.0 * s, rgba(196, 162, 101, 0.46));

        self.draw_text(
            "原生引擎监控 (D3D11)",
            &self.formats.display_ribbon,
            RectF::new(r.x + 12.0 * s, r.y + 8.0 * s, r.w - 24.0 * s, 18.0 * s),
            rgba(230, 201, 143, 0.96),
        );
        self.draw_line(
            r.x + 10.0 * s,
            r.y + 29.0 * s,
            r.right() - 10.0 * s,
            r.y + 29.0 * s,
            0.8 * s,
            rgba(196, 162, 101, 0.24),
        );

        let rows = [
            ("FPS", format!("{:.1}", hud.telemetry.fps)),
            ("CPU (单核)", format!("{:.2}%", hud.telemetry.cpu_pct)),
            ("工作集 RAM", format!("{:.1} MB", hud.telemetry.ws_mb)),
            ("私有内存", format!("{:.1} MB", hud.telemetry.private_mb)),
        ];
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = r.y + 36.0 * s + (i as f32) * 20.0 * s;
            self.draw_text(
                k,
                &self.formats.mono_small,
                RectF::new(r.x + 12.0 * s, y, 86.0 * s, 18.0 * s),
                rgba(200, 196, 206, 0.88),
            );
            self.draw_text(
                v,
                &self.formats.mono_right,
                RectF::new(r.x + 86.0 * s, y, r.w - 98.0 * s, 18.0 * s),
                rgba(124, 194, 240, 0.98),
            );
        }
    }

    fn draw_chat_panel(&self, hud: &HudState, layout: &HudLayout, s: f32) {
        let r = layout.chat_rect;
        self.draw_velvet_filigree_card(r, 18.0 * s, 20.0 * s, s);

        // Quill icon
        self.draw_svg(
            SvgAssetId::IconQuillInput,
            RectF::new(r.x + 14.0 * s, r.y + 16.0 * s, 17.0 * s, 17.0 * s),
            0.96,
        );

        // Input field text + live IME composition + blinking lapis caret
        let input_r = layout.chat_input_rect;
        if hud.input_text.is_empty() && hud.ime_composition.is_empty() {
            self.draw_text(
                "在此轻语，按 Enter 如落墨般送达...",
                &self.formats.serif_input,
                input_r,
                rgba(207, 200, 219, 0.56),
            );
        } else {
            let mut combined = hud.input_text.clone();
            if !hud.ime_composition.is_empty() {
                combined.push('[');
                combined.push_str(&hud.ime_composition);
                combined.push(']');
            }
            if hud.caret_blink_secs < 0.55 {
                combined.push('▏');
            }
            self.draw_text(
                &combined,
                &self.formats.serif_input,
                input_r,
                rgba(246, 241, 231, 0.99),
            );
        }

        // Crimson wax-seal submit button (`落墨`)
        let send_r = layout.chat_send_rect;
        let send_hover = hud.hovered_hit == HudHit::ChatSend;
        self.fill_rr(
            send_r,
            send_r.h * 0.5,
            if send_hover {
                rgba(182, 72, 90, 0.98)
            } else {
                rgba(158, 59, 73, 0.94)
            },
        );
        self.stroke_rr(send_r, send_r.h * 0.5, 0.95 * s, rgba(223, 192, 134, 0.56));
        self.draw_text(
            "落墨",
            &self.formats.display_ribbon_center,
            send_r,
            rgba(250, 244, 236, 1.0),
        );

        // Ornamental divider
        self.draw_svg(
            SvgAssetId::HeaderLaceDivider,
            RectF::new(r.x + 14.0 * s, r.y + 47.0 * s, r.w - 28.0 * s, 8.0 * s),
            0.90,
        );

        // Bottom quick vision chips
        let d_r = layout.chat_desktop_rect;
        self.fill_rr(
            d_r,
            d_r.h * 0.5,
            if hud.hovered_hit == HudHit::ChatDesktop {
                rgba(196, 162, 101, 0.22)
            } else {
                rgba(36, 30, 46, 0.86)
            },
        );
        self.stroke_rr(d_r, d_r.h * 0.5, 0.85 * s, rgba(196, 162, 101, 0.34));
        self.draw_text(
            "✦ 看看桌面",
            &self.formats.display_small_center,
            d_r,
            rgba(223, 216, 232, 0.94),
        );

        let s_r = layout.chat_selfie_rect;
        self.fill_rr(
            s_r,
            s_r.h * 0.5,
            if hud.hovered_hit == HudHit::ChatSelfie {
                rgba(59, 102, 184, 0.38)
            } else {
                rgba(36, 30, 46, 0.86)
            },
        );
        self.stroke_rr(s_r, s_r.h * 0.5, 0.85 * s, rgba(124, 194, 240, 0.42));
        self.draw_text(
            "❖ 合影视野",
            &self.formats.display_small_center,
            s_r,
            rgba(158, 209, 246, 0.96),
        );
    }
}

/// Load `Data/Fonts/{ZCOOLXiaoWei-Regular,LXGWWenKai-Regular,CinzelDecorative-Bold}.ttf`
/// into a private DirectWrite font collection and dynamically discover their exact internal
/// family names so typography matches the React UI 1:1.
fn load_bundled_fonts(
    dwrite: &IDWriteFactory5,
    project_root: Option<&Path>,
) -> (Option<IDWriteFontCollection>, String, String, String) {
    let fallback_cn = "Microsoft YaHei UI".to_string();
    let fallback_latin = "Georgia".to_string();
    let Some(root) = project_root else {
        return (None, fallback_cn.clone(), fallback_cn, fallback_latin);
    };
    let fonts_dir = root.join("Data").join("Fonts");
    let candidates = [
        fonts_dir.join("ZCOOLXiaoWei-Regular.ttf"),
        fonts_dir.join("LXGWWenKai-Regular.ttf"),
        fonts_dir.join("CinzelDecorative-Bold.ttf"),
    ];

    let Ok(builder) = (unsafe { dwrite.CreateFontSetBuilder() }) else {
        return (None, fallback_cn.clone(), fallback_cn, fallback_latin);
    };
    let mut added = 0usize;
    for path in &candidates {
        if path.is_file() {
            let h = HSTRING::from(path.as_os_str());
            if let Ok(file_ref) = unsafe { dwrite.CreateFontFileReference(&h, None) } {
                if unsafe { builder.AddFontFile(&file_ref) }.is_ok() {
                    added += 1;
                }
            }
        }
    }
    if added == 0 {
        return (None, fallback_cn.clone(), fallback_cn, fallback_latin);
    }
    let Ok(font_set) = (unsafe { builder.CreateFontSet() }) else {
        return (None, fallback_cn.clone(), fallback_cn, fallback_latin);
    };
    let Ok(col1) = (unsafe { dwrite.CreateFontCollectionFromFontSet(&font_set) }) else {
        return (None, fallback_cn.clone(), fallback_cn, fallback_latin);
    };

    let mut display_family = fallback_cn.clone();
    let mut serif_family = fallback_cn;
    let mut grimoire_family = fallback_latin;

    let count = unsafe { col1.GetFontFamilyCount() };
    for idx in 0..count {
        if let Ok(family) = unsafe { col1.GetFontFamily(idx) } {
            if let Ok(names) = unsafe { family.GetFamilyNames() } {
                if let Ok(len) = unsafe { names.GetStringLength(0) } {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    if unsafe { names.GetString(0, &mut buf) }.is_ok() {
                        let name = String::from_utf16_lossy(&buf[..len as usize]);
                        let low = name.to_lowercase();
                        if low.contains("xiaowei") || low.contains("小薇") {
                            display_family = name;
                        } else if low.contains("wenkai") || low.contains("文楷") {
                            serif_family = name;
                        } else if low.contains("cinzel") {
                            grimoire_family = name;
                        }
                    }
                }
            }
        }
    }

    let collection: Option<IDWriteFontCollection> = col1.cast().ok();
    (collection, display_family, serif_family, grimoire_family)
}

fn make_fmt(
    dwrite: &IDWriteFactory5,
    collection: Option<&IDWriteFontCollection>,
    family: &str,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    style: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STYLE,
    size_px: f32,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
    valign: windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT,
    wrap: bool,
) -> Result<IDWriteTextFormat, String> {
    let h_fam = HSTRING::from(family);
    let h_loc = HSTRING::from("zh-CN");
    let use_custom = collection.is_some()
        && !family.eq_ignore_ascii_case("Microsoft YaHei UI")
        && !family.eq_ignore_ascii_case("Georgia")
        && !family.eq_ignore_ascii_case("Consolas");
    let fmt = unsafe {
        dwrite
            .CreateTextFormat(
                &h_fam,
                if use_custom { collection } else { None },
                weight,
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                size_px,
                &h_loc,
            )
            .map_err(|e| format!("CreateTextFormat({family}) failed: {e}"))?
    };
    unsafe {
        let _ = fmt.SetTextAlignment(align);
        let _ = fmt.SetParagraphAlignment(valign);
        let _ = fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        });
    }
    Ok(fmt)
}

fn build_cached_formats(
    dwrite: &IDWriteFactory5,
    col: Option<&IDWriteFontCollection>,
    display: &str,
    serif: &str,
    grimoire: &str,
    s: f32,
) -> Result<CachedFormats, String> {
    Ok(CachedFormats {
        dpi_scale: s,
        display_speaker: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            15.0 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        display_crest: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            13.0 * s,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        display_row: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            13.5 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        display_small_center: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            11.0 * s,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        display_ribbon: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            11.5 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        display_ribbon_center: make_fmt(
            dwrite,
            col,
            display,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            12.0 * s,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        grimoire_epigraph: make_fmt(
            dwrite,
            col,
            grimoire,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            8.2 * s,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        grimoire_value: make_fmt(
            dwrite,
            col,
            grimoire,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            11.5 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        serif_body: make_fmt(
            dwrite,
            col,
            serif,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            15.5 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
        )?,
        serif_jp_italic: make_fmt(
            dwrite,
            col,
            serif,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_ITALIC,
            12.0 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
        )?,
        serif_sub: make_fmt(
            dwrite,
            col,
            serif,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            10.2 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        serif_input: make_fmt(
            dwrite,
            col,
            serif,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            13.5 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        mono_small: make_fmt(
            dwrite,
            None,
            "Consolas",
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            11.0 * s,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
        mono_right: make_fmt(
            dwrite,
            None,
            "Consolas",
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            11.0 * s,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
        )?,
    })
}
