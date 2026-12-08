//! Pure-Rust HiDPI SVG asset rasterizer (`resvg` + `tiny-skia`) replicating the
//! approved *Wandering Witch* companion iconography, brooch medallion, and Victorian
//! filigree ornaments into premultiplied BGRA8 bitmaps for Direct2D/D3D11 blitting.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SvgAssetId {
    BroochMedallion,
    CornerScrollTL,
    CornerScrollTR,
    CornerScrollBL,
    CornerScrollBR,
    TopLaceArch,
    BottomLaceFlourish,
    LeftCrescentTrack,
    HeaderLaceDivider,
    FolioDivider,
    BridgeFilament,
    IconResonanceChime,
    IconResonanceChimeActive,
    IconQuillLetter,
    IconQuillLetterActive,
    IconTravelGrimoire,
    IconStarChronicle,
    IconStarChronicleActive,
    IconLapisMonocle,
    IconStarBellOn,
    IconStarBellMuted,
    IconCrescentSlumber,
    IconCrescentSlumberActive,
    IconAstrolabeCompass,
    IconWinMin,
    IconWinMax,
    IconWinRestore,
    IconWinClose,
    IconCompassRose,
    IconStarlightOrbit,
    IconBubbleMin,
    IconQuillInput,
}

pub const ALL_SVG_ASSETS: &[SvgAssetId] = &[
    SvgAssetId::BroochMedallion,
    SvgAssetId::CornerScrollTL,
    SvgAssetId::CornerScrollTR,
    SvgAssetId::CornerScrollBL,
    SvgAssetId::CornerScrollBR,
    SvgAssetId::TopLaceArch,
    SvgAssetId::BottomLaceFlourish,
    SvgAssetId::LeftCrescentTrack,
    SvgAssetId::HeaderLaceDivider,
    SvgAssetId::FolioDivider,
    SvgAssetId::BridgeFilament,
    SvgAssetId::IconResonanceChime,
    SvgAssetId::IconResonanceChimeActive,
    SvgAssetId::IconQuillLetter,
    SvgAssetId::IconQuillLetterActive,
    SvgAssetId::IconTravelGrimoire,
    SvgAssetId::IconStarChronicle,
    SvgAssetId::IconStarChronicleActive,
    SvgAssetId::IconLapisMonocle,
    SvgAssetId::IconStarBellOn,
    SvgAssetId::IconStarBellMuted,
    SvgAssetId::IconCrescentSlumber,
    SvgAssetId::IconCrescentSlumberActive,
    SvgAssetId::IconAstrolabeCompass,
    SvgAssetId::IconWinMin,
    SvgAssetId::IconWinMax,
    SvgAssetId::IconWinRestore,
    SvgAssetId::IconWinClose,
    SvgAssetId::IconCompassRose,
    SvgAssetId::IconStarlightOrbit,
    SvgAssetId::IconBubbleMin,
    SvgAssetId::IconQuillInput,
];

/// Rasterized premultiplied BGRA8 sprite ready for `ID2D1DeviceContext::CreateBitmap`.
#[derive(Debug, Clone)]
pub struct RasterizedSvg {
    pub id: SvgAssetId,
    pub width: u32,
    pub height: u32,
    /// Premultiplied BGRA8 bytes (`width * height * 4`).
    pub bgra: Vec<u8>,
}

/// Logical DIP base dimensions `(width, height)` for each SVG asset.
pub fn logical_size(id: SvgAssetId) -> (f32, f32) {
    match id {
        SvgAssetId::BroochMedallion => (28.0, 28.0),
        SvgAssetId::CornerScrollTL
        | SvgAssetId::CornerScrollTR
        | SvgAssetId::CornerScrollBL
        | SvgAssetId::CornerScrollBR => (28.0, 28.0),
        SvgAssetId::TopLaceArch => (176.0, 12.0),
        SvgAssetId::BottomLaceFlourish => (156.0, 10.0),
        SvgAssetId::LeftCrescentTrack => (18.0, 120.0),
        SvgAssetId::HeaderLaceDivider => (320.0, 8.0),
        SvgAssetId::FolioDivider => (200.0, 10.0),
        SvgAssetId::BridgeFilament => (16.0, 14.0),
        SvgAssetId::IconResonanceChime
        | SvgAssetId::IconResonanceChimeActive
        | SvgAssetId::IconQuillLetter
        | SvgAssetId::IconQuillLetterActive
        | SvgAssetId::IconTravelGrimoire
        | SvgAssetId::IconStarChronicle
        | SvgAssetId::IconStarChronicleActive
        | SvgAssetId::IconLapisMonocle => (18.0, 18.0),
        SvgAssetId::IconStarBellOn
        | SvgAssetId::IconStarBellMuted
        | SvgAssetId::IconCrescentSlumber
        | SvgAssetId::IconCrescentSlumberActive
        | SvgAssetId::IconAstrolabeCompass => (16.0, 16.0),
        SvgAssetId::IconWinMin
        | SvgAssetId::IconWinMax
        | SvgAssetId::IconWinRestore
        | SvgAssetId::IconWinClose => (15.0, 15.0),
        SvgAssetId::IconCompassRose | SvgAssetId::IconStarlightOrbit => (14.0, 14.0),
        SvgAssetId::IconBubbleMin => (13.0, 13.0),
        SvgAssetId::IconQuillInput => (17.0, 17.0),
    }
}

fn svg_source(id: SvgAssetId) -> &'static str {
    match id {
        SvgAssetId::BroochMedallion => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none">
              <path d="M9 24 A 15 15 0 0 1 39 24" stroke="#E6C98F" stroke-width="2.9" stroke-linecap="round"/>
              <circle cx="13.5" cy="15.5" r="2.2" fill="#B83346"/>
              <circle cx="34.5" cy="15.5" r="2.2" fill="#B83346"/>
              <polygon points="24,11 32,26 16,26" stroke="#C4A265" stroke-width="1.4" fill="none"/>
              <polygon points="24,30 32,15 16,15" stroke="#C4A265" stroke-width="1.4" fill="none"/>
              <path d="M15 28 C15 28 12.5 33 12.5 35 A 2.5 2.5 0 0 0 17.5 35 C17.5 33 15 28 15 28 Z" fill="#3B66B8" stroke="#7CC2F0" stroke-width="0.85"/>
              <path d="M24 31 C24 31 21 37 21 39.5 A 3 3 0 0 0 27 39.5 C27 37 24 31 24 31 Z" fill="#3B66B8" stroke="#7CC2F0" stroke-width="0.85"/>
              <path d="M33 28 C33 28 30.5 33 30.5 35 A 2.5 2.5 0 0 0 35.5 35 C35.5 33 33 28 33 28 Z" fill="#3B66B8" stroke="#7CC2F0" stroke-width="0.85"/>
            </svg>"##
        }
        SvgAssetId::CornerScrollTL => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none">
              <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="#DFC086" stroke-width="1.05" stroke-opacity="0.68"/>
              <path d="M6 19 C6 11 9 6 19 6" stroke="#DFC086" stroke-width="0.78" stroke-opacity="0.44"/>
              <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.78"/>
              <circle cx="5.2" cy="5.2" r="1.25" fill="#7CC2F0" fill-opacity="0.9"/>
            </svg>"##
        }
        SvgAssetId::CornerScrollTR => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none">
              <g transform="translate(32,0) scale(-1,1)">
                <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="#DFC086" stroke-width="1.05" stroke-opacity="0.60"/>
                <path d="M6 19 C6 11 9 6 19 6" stroke="#DFC086" stroke-width="0.78" stroke-opacity="0.38"/>
                <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.68"/>
                <circle cx="5.2" cy="5.2" r="1.15" fill="#DFC086" fill-opacity="0.78"/>
              </g>
            </svg>"##
        }
        SvgAssetId::CornerScrollBL => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none">
              <g transform="translate(0,32) scale(1,-1)">
                <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="#DFC086" stroke-width="1.05" stroke-opacity="0.62"/>
                <path d="M6 19 C6 11 9 6 19 6" stroke="#DFC086" stroke-width="0.78" stroke-opacity="0.38"/>
                <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.68"/>
                <circle cx="5.2" cy="5.2" r="1.15" fill="#7CC2F0" fill-opacity="0.82"/>
              </g>
            </svg>"##
        }
        SvgAssetId::CornerScrollBR => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none">
              <g transform="translate(32,32) scale(-1,-1)">
                <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="#DFC086" stroke-width="1.05" stroke-opacity="0.56"/>
                <path d="M6 19 C6 11 9 6 19 6" stroke="#DFC086" stroke-width="0.78" stroke-opacity="0.34"/>
                <circle cx="5.2" cy="5.2" r="1.15" fill="#DFC086" fill-opacity="0.72"/>
              </g>
            </svg>"##
        }
        SvgAssetId::TopLaceArch => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 14" fill="none">
              <path d="M8 7 H74 C82 7 86 2.5 92 2.5" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.50"/>
              <path d="M192 7 H126 C118 7 114 2.5 108 2.5" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.50"/>
              <path d="M74 7 C80 10.5 87 10.5 93 7" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.46"/>
              <path d="M126 7 C120 10.5 113 10.5 107 7" stroke="#DFC086" stroke-width="0.85" stroke-opacity="0.46"/>
              <circle cx="83" cy="7" r="1.05" fill="#DFC086" fill-opacity="0.72"/>
              <circle cx="117" cy="7" r="1.05" fill="#DFC086" fill-opacity="0.72"/>
              <path d="M100 1.5 L101.6 5.4 L105.5 7 L101.6 8.6 L100 12.5 L98.4 8.6 L94.5 7 L98.4 5.4 Z" fill="#DFC086" fill-opacity="0.90"/>
              <circle cx="100" cy="7" r="1.25" fill="#7CC2F0"/>
            </svg>"##
        }
        SvgAssetId::BottomLaceFlourish => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 180 12" fill="none">
              <path d="M6 6 H72 C78 6 82 9.5 88 9.5" stroke="#C4A265" stroke-width="0.78" stroke-opacity="0.45"/>
              <path d="M174 6 H108 C102 6 98 9.5 92 9.5" stroke="#C4A265" stroke-width="0.78" stroke-opacity="0.45"/>
              <path d="M90 2.5 L93 6 L90 9.5 L87 6 Z" stroke="#DFC086" stroke-width="0.9" fill="#7CC2F0" fill-opacity="0.46"/>
              <circle cx="78" cy="6" r="0.95" fill="#DFC086" fill-opacity="0.62"/>
              <circle cx="102" cy="6" r="0.95" fill="#DFC086" fill-opacity="0.62"/>
            </svg>"##
        }
        SvgAssetId::LeftCrescentTrack => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 140" fill="none">
              <line x1="12" y1="2" x2="12" y2="44" stroke="#DFC086" stroke-width="0.95" stroke-opacity="0.54"/>
              <circle cx="12" cy="36" r="1.15" fill="#DFC086" fill-opacity="0.75"/>
              <path d="M16.5 52 A 9.5 9.5 0 1 0 16.5 76 A 7.3 7.3 0 1 1 16.5 52 Z" fill="#DFC086" fill-opacity="0.92"/>
              <path d="M15 60.5 L16.2 63.2 L19 64.2 L16.2 65.2 L15 68 L13.8 65.2 L11 64.2 L13.8 63.2 Z" fill="#7CC2F0"/>
              <polygon points="12,84 15.2,89 12,94 8.8,89" stroke="#DFC086" stroke-width="1" fill="#7CC2F0" fill-opacity="0.24"/>
              <circle cx="12" cy="100" r="1.15" fill="#DFC086" fill-opacity="0.70"/>
              <line x1="12" y1="105" x2="12" y2="138" stroke="#DFC086" stroke-width="0.95" stroke-opacity="0.54"/>
            </svg>"##
        }
        SvgAssetId::HeaderLaceDivider => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 8" fill="none">
              <line x1="0" y1="4" x2="128" y2="4" stroke="#C4A265" stroke-width="0.8" stroke-opacity="0.38"/>
              <path d="M140 4 L144 1.5 L148 4 L144 6.5 Z" stroke="#DFC086" stroke-width="0.8" fill="none" stroke-opacity="0.72"/>
              <circle cx="160" cy="4" r="1.5" fill="#7CC2F0" fill-opacity="0.86"/>
              <path d="M172 4 L176 1.5 L180 4 L176 6.5 Z" stroke="#DFC086" stroke-width="0.8" fill="none" stroke-opacity="0.72"/>
              <line x1="192" y1="4" x2="320" y2="4" stroke="#C4A265" stroke-width="0.8" stroke-opacity="0.26"/>
            </svg>"##
        }
        SvgAssetId::FolioDivider => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 10" fill="none">
              <line x1="4" y1="5" x2="78" y2="5" stroke="#C4A265" stroke-width="0.8" stroke-opacity="0.38"/>
              <circle cx="88" cy="5" r="1.1" fill="#7CC2F0" fill-opacity="0.82"/>
              <path d="M100 1.2 L101.3 3.9 L104 5 L101.3 6.1 L100 8.8 L98.7 6.1 L96 5 L98.7 3.9 Z" fill="#DFC086" fill-opacity="0.88"/>
              <circle cx="112" cy="5" r="1.1" fill="#7CC2F0" fill-opacity="0.82"/>
              <line x1="122" y1="5" x2="196" y2="5" stroke="#C4A265" stroke-width="0.8" stroke-opacity="0.38"/>
            </svg>"##
        }
        SvgAssetId::BridgeFilament => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 14" fill="none">
              <line x1="0" y1="7" x2="16" y2="7" stroke="#DFC086" stroke-width="1.1" stroke-opacity="0.72"/>
              <path d="M8 3.2 L9.7 7 L8 10.8 L6.3 7 Z" fill="#7CC2F0" fill-opacity="0.92" stroke="#DFC086" stroke-width="0.75"/>
            </svg>"##
        }
        SvgAssetId::IconResonanceChime => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M12 2.5V5" stroke="#DFC086" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M7.5 8.5 A 5.2 5.2 0 0 1 16.5 8.5" stroke="#DFC086" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M12 6.8 L15.4 12 L12 17.6 L8.6 12 Z" stroke="#DFC086" stroke-width="1.3" fill="#4D5193" fill-opacity="0.45"/>
              <path d="M12 9.4 L13.4 12 L12 14.6 L10.6 12 Z" fill="#7CC2F0"/>
              <path d="M4.8 10.2 C3.7 11.4 3.7 13.1 4.8 14.3" stroke="#7CC2F0" stroke-width="1.2" stroke-linecap="round" stroke-opacity="0.85"/>
              <path d="M19.2 10.2 C20.3 11.4 20.3 13.1 19.2 14.3" stroke="#7CC2F0" stroke-width="1.2" stroke-linecap="round" stroke-opacity="0.85"/>
              <path d="M9.5 20.5 H14.5 M12 17.6 V20.5" stroke="#DFC086" stroke-width="1.25" stroke-linecap="round" stroke-opacity="0.75"/>
            </svg>"##
        }
        SvgAssetId::IconResonanceChimeActive => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M12 2.5V5" stroke="#F5A3AF" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M7.5 8.5 A 5.2 5.2 0 0 1 16.5 8.5" stroke="#F5A3AF" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M12 6.8 L15.4 12 L12 17.6 L8.6 12 Z" stroke="#F5A3AF" stroke-width="1.3" fill="#E06B7A" fill-opacity="0.48"/>
              <path d="M12 9.4 L13.4 12 L12 14.6 L10.6 12 Z" fill="#F8B4BE"/>
              <path d="M4.8 10.2 C3.7 11.4 3.7 13.1 4.8 14.3" stroke="#F08A98" stroke-width="1.2" stroke-linecap="round"/>
              <path d="M19.2 10.2 C20.3 11.4 20.3 13.1 19.2 14.3" stroke="#F08A98" stroke-width="1.2" stroke-linecap="round"/>
              <path d="M9.5 20.5 H14.5 M12 17.6 V20.5" stroke="#F5A3AF" stroke-width="1.25" stroke-linecap="round"/>
            </svg>"##
        }
        SvgAssetId::IconQuillLetter => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M19.8 4.2 C15.2 4.6 11.1 7.6 8.6 12.6 L7.2 16.8 L11.4 15.4 C16.4 12.9 19.4 8.8 19.8 4.2 Z" stroke="#DFC086" stroke-width="1.3" stroke-linejoin="round" fill="#DFC086" fill-opacity="0.10"/>
              <path d="M18.6 5.4 L5.2 18.8" stroke="#DFC086" stroke-width="1.25" stroke-linecap="round"/>
              <path d="M4.5 19.5 H16.5" stroke="#DFC086" stroke-width="1.25" stroke-linecap="round" stroke-opacity="0.72"/>
              <circle cx="17.2" cy="17.2" r="2.3" stroke="#DFC086" stroke-width="1.15" fill="#3B66B8" fill-opacity="0.62"/>
              <circle cx="17.2" cy="17.2" r="0.85" fill="#F6F1E7"/>
            </svg>"##
        }
        SvgAssetId::IconQuillLetterActive => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M19.8 4.2 C15.2 4.6 11.1 7.6 8.6 12.6 L7.2 16.8 L11.4 15.4 C16.4 12.9 19.4 8.8 19.8 4.2 Z" stroke="#F2D9A2" stroke-width="1.35" stroke-linejoin="round" fill="#DFC086" fill-opacity="0.24"/>
              <path d="M18.6 5.4 L5.2 18.8" stroke="#F2D9A2" stroke-width="1.3" stroke-linecap="round"/>
              <path d="M4.5 19.5 H16.5" stroke="#F2D9A2" stroke-width="1.25" stroke-linecap="round"/>
              <circle cx="17.2" cy="17.2" r="2.3" stroke="#F2D9A2" stroke-width="1.15" fill="#7CC2F0" fill-opacity="0.72"/>
              <circle cx="17.2" cy="17.2" r="0.85" fill="#F6F1E7"/>
            </svg>"##
        }
        SvgAssetId::IconTravelGrimoire => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M5.5 4.2 C5.5 3.3 6.2 2.8 7.1 2.8 H18.2 C18.8 2.8 19.2 3.2 19.2 3.8 V19.6 C19.2 20.2 18.8 20.6 18.2 20.6 H7.1 C6.2 20.6 5.5 20 5.5 19.1 V4.2 Z" stroke="#DFC086" stroke-width="1.3" fill="#DFC086" fill-opacity="0.08"/>
              <path d="M8.2 2.9 V20.5" stroke="#DFC086" stroke-width="1.1" stroke-opacity="0.58"/>
              <path d="M13.6 7.8 L14.5 10.1 L16.8 11 L14.5 11.9 L13.6 14.2 L12.7 11.9 L10.4 11 L12.7 10.1 Z" fill="#7CC2F0" fill-opacity="0.90"/>
              <path d="M16.5 15.8 H20.4" stroke="#DFC086" stroke-width="1.5" stroke-linecap="round"/>
              <circle cx="19.6" cy="15.8" r="1.2" fill="#DFC086"/>
            </svg>"##
        }
        SvgAssetId::IconStarChronicle => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M3.2 6.2 C5.8 5 9 5.1 12 6.8 C15 5.1 18.2 5 20.8 6.2 V18.4 C18.2 17.2 15 17.3 12 19 C9 17.3 5.8 17.2 3.2 18.4 V6.2 Z" stroke="#DFC086" stroke-width="1.3" stroke-linejoin="round" fill="#DFC086" fill-opacity="0.07"/>
              <path d="M12 6.8 V19" stroke="#DFC086" stroke-width="1.1" stroke-opacity="0.58"/>
              <path d="M15.8 6 V13.5 L17.3 12.2 L18.8 13.5 V5.9" fill="#3B66B8" fill-opacity="0.74" stroke="#DFC086" stroke-width="0.85"/>
              <path d="M7.6 9.5 L8.2 11 L9.7 11.6 L8.2 12.2 L7.6 13.7 L7 12.2 L5.5 11.6 L7 11 Z" fill="#7CC2F0"/>
            </svg>"##
        }
        SvgAssetId::IconStarChronicleActive => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M3.2 6.2 C5.8 5 9 5.1 12 6.8 C15 5.1 18.2 5 20.8 6.2 V18.4 C18.2 17.2 15 17.3 12 19 C9 17.3 5.8 17.2 3.2 18.4 V6.2 Z" stroke="#F2D9A2" stroke-width="1.35" stroke-linejoin="round" fill="#DFC086" fill-opacity="0.20"/>
              <path d="M12 6.8 V19" stroke="#F2D9A2" stroke-width="1.1" stroke-opacity="0.7"/>
              <path d="M15.8 6 V13.5 L17.3 12.2 L18.8 13.5 V5.9" fill="#DFC086" fill-opacity="0.85" stroke="#F2D9A2" stroke-width="0.85"/>
              <path d="M7.6 9.5 L8.2 11 L9.7 11.6 L8.2 12.2 L7.6 13.7 L7 12.2 L5.5 11.6 L7 11 Z" fill="#7CC2F0"/>
            </svg>"##
        }
        SvgAssetId::IconLapisMonocle => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M2.6 12 C5.4 7.6 8.5 5.8 12 5.8 C15.5 5.8 18.6 7.6 21.4 12 C18.6 16.4 15.5 18.2 12 18.2 C8.5 18.2 5.4 16.4 2.6 12 Z" stroke="#DFC086" stroke-width="1.3"/>
              <circle cx="12" cy="12" r="3.4" stroke="#DFC086" stroke-width="1.2" fill="#4D5193" fill-opacity="0.48"/>
              <path d="M12 9.4 L12.8 11.2 L14.6 12 L12.8 12.8 L12 14.6 L11.2 12.8 L9.4 12 L11.2 11.2 Z" fill="#7CC2F0"/>
              <circle cx="12" cy="3.5" r="0.85" fill="#DFC086" fill-opacity="0.78"/>
              <circle cx="12" cy="20.5" r="0.85" fill="#DFC086" fill-opacity="0.78"/>
            </svg>"##
        }
        SvgAssetId::IconStarBellOn => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M12 4 C8.6 4 6.5 6.5 6.5 10.2 C6.5 13.4 5.4 15.3 4.2 16.6 H19.8 C18.6 15.3 17.5 13.4 17.5 10.2 C17.5 6.5 15.4 4 12 4 Z" stroke="#D2ECFF" stroke-width="1.35" stroke-linejoin="round" fill="#7CC2F0" fill-opacity="0.24"/>
              <path d="M9.8 18.4 A 2.3 2.3 0 0 0 14.2 18.4" stroke="#D2ECFF" stroke-width="1.35" stroke-linecap="round"/>
              <circle cx="12" cy="10.8" r="1.4" fill="#7CC2F0"/>
              <path d="M3.2 8.2 C2.3 9.5 2.3 11.1 3.2 12.4 M20.8 8.2 C21.7 9.5 21.7 11.1 20.8 12.4" stroke="#7CC2F0" stroke-width="1.2" stroke-linecap="round"/>
            </svg>"##
        }
        SvgAssetId::IconStarBellMuted => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M12 4 C8.6 4 6.5 6.5 6.5 10.2 C6.5 13.4 5.4 15.3 4.2 16.6 H19.8 C18.6 15.3 17.5 13.4 17.5 10.2 C17.5 6.5 15.4 4 12 4 Z" stroke="#CFC8DB" stroke-width="1.35" stroke-linejoin="round"/>
              <path d="M9.8 18.4 A 2.3 2.3 0 0 0 14.2 18.4" stroke="#CFC8DB" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M4.5 4.5 L19.5 19.5" stroke="#CFC8DB" stroke-width="1.35" stroke-linecap="round" stroke-opacity="0.85"/>
            </svg>"##
        }
        SvgAssetId::IconCrescentSlumber => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M3.5 11.2 C6 14.6 8.8 16.1 12 16.1 C15.2 16.1 18 14.6 20.5 11.2" stroke="#CFC8DB" stroke-width="1.45" stroke-linecap="round"/>
              <path d="M7.2 14.8 L5.8 17.4 M12 16.1 V19 M16.8 14.8 L18.2 17.4" stroke="#CFC8DB" stroke-width="1.3" stroke-linecap="round"/>
              <path d="M16.2 5.4 A 3.4 3.4 0 1 0 19.2 9.4 A 2.7 2.7 0 1 1 16.2 5.4 Z" fill="#DFC086" fill-opacity="0.88"/>
            </svg>"##
        }
        SvgAssetId::IconCrescentSlumberActive => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M3.5 11.2 C6 14.6 8.8 16.1 12 16.1 C15.2 16.1 18 14.6 20.5 11.2" stroke="#FCE0E4" stroke-width="1.45" stroke-linecap="round"/>
              <path d="M7.2 14.8 L5.8 17.4 M12 16.1 V19 M16.8 14.8 L18.2 17.4" stroke="#FCE0E4" stroke-width="1.3" stroke-linecap="round"/>
              <path d="M16.2 5.4 A 3.4 3.4 0 1 0 19.2 9.4 A 2.7 2.7 0 1 1 16.2 5.4 Z" fill="#F08A98" fill-opacity="0.95"/>
            </svg>"##
        }
        SvgAssetId::IconAstrolabeCompass => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="12" r="8.2" stroke="#E6C98F" stroke-width="1.25" stroke-opacity="0.90"/>
              <circle cx="12" cy="12" r="4.8" stroke="#E6C98F" stroke-width="0.95" stroke-dasharray="2 2" stroke-opacity="0.68"/>
              <path d="M12 2.2 V5.4 M12 18.6 V21.8 M2.2 12 H5.4 M18.6 12 H21.8" stroke="#E6C98F" stroke-width="1.25" stroke-linecap="round"/>
              <path d="M12 7.2 L13.4 10.6 L16.8 12 L13.4 13.4 L12 16.8 L10.6 13.4 L7.2 12 L10.6 10.6 Z" fill="#7CC2F0" fill-opacity="0.88"/>
            </svg>"##
        }
        SvgAssetId::IconWinMin => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none">
              <path d="M3.5 11.5 H7.2 M10.8 11.5 H14.5" stroke="#D8CBB8" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M9 9.5 L10.8 11.5 L9 13.5 L7.2 11.5 Z" stroke="#D8CBB8" stroke-width="1.1" fill="#7CC2F0" fill-opacity="0.48"/>
              <circle cx="3.5" cy="11.5" r="0.7" fill="#D8CBB8"/>
              <circle cx="14.5" cy="11.5" r="0.7" fill="#D8CBB8"/>
            </svg>"##
        }
        SvgAssetId::IconWinMax => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none">
              <path d="M3.5 6.8 V4.6 C3.5 3.9 4 3.5 4.7 3.5 H6.8" stroke="#D8CBB8" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M11.2 3.5 H13.3 C14 3.5 14.5 3.9 14.5 4.6 V6.8" stroke="#D8CBB8" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M14.5 11.2 V13.4 C14.5 14.1 14 14.5 13.3 14.5 H11.2" stroke="#D8CBB8" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M6.8 14.5 H4.7 C4 14.5 3.5 14.1 3.5 13.4 V11.2" stroke="#D8CBB8" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M9 6.6 L9.9 8.1 L11.4 9 L9.9 9.9 L9 11.4 L8.1 9.9 L6.6 9 L8.1 8.1 Z" fill="#D8CBB8" fill-opacity="0.86"/>
              <circle cx="9" cy="9" r="0.95" fill="#7CC2F0"/>
            </svg>"##
        }
        SvgAssetId::IconWinRestore => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none">
              <path d="M6.5 5.2 V4.2 C6.5 3.6 7 3.2 7.6 3.2 H13.8 C14.4 3.2 14.8 3.6 14.8 4.2 V10.4 C14.8 11 14.4 11.5 13.8 11.5 H12.8" stroke="#D8CBB8" stroke-width="1.2" stroke-linecap="round"/>
              <rect x="3.4" y="6.3" width="8.3" height="8.3" rx="1.5" stroke="#D8CBB8" stroke-width="1.25"/>
              <path d="M7.55 8.8 L8.25 10.45 L7.55 12.1 L6.85 10.45 Z" fill="#7CC2F0" fill-opacity="0.75"/>
            </svg>"##
        }
        SvgAssetId::IconWinClose => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none">
              <path d="M4.6 4.6 L13.4 13.4 M13.4 4.6 L4.6 13.4" stroke="#E0C8C0" stroke-width="1.35" stroke-linecap="round"/>
              <path d="M9 6.7 L10.3 9 L9 11.3 L7.7 9 Z" fill="#1B1724" stroke="#E0C8C0" stroke-width="1"/>
              <circle cx="9" cy="9" r="0.95" fill="#F08A98"/>
            </svg>"##
        }
        SvgAssetId::IconCompassRose => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none">
              <circle cx="10" cy="10" r="6.8" stroke="#DFC086" stroke-width="1.15" stroke-opacity="0.62"/>
              <path d="M10 2 L11.5 8.5 L18 10 L11.5 11.5 L10 18 L8.5 11.5 L2 10 L8.5 8.5 Z" stroke="#DFC086" stroke-width="1.2" stroke-linejoin="round"/>
              <circle cx="10" cy="10" r="1.35" fill="#7CC2F0"/>
            </svg>"##
        }
        SvgAssetId::IconStarlightOrbit => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none">
              <ellipse cx="10" cy="10" rx="7.6" ry="3.4" transform="rotate(-26 10 10)" stroke="#DFC086" stroke-width="1.15" stroke-opacity="0.68"/>
              <ellipse cx="10" cy="10" rx="7.6" ry="3.4" transform="rotate(26 10 10)" stroke="#DFC086" stroke-width="1.15" stroke-opacity="0.68"/>
              <path d="M10 5.4 L11.2 8.8 L14.6 10 L11.2 11.2 L10 14.6 L8.8 11.2 L5.4 10 L8.8 8.8 Z" fill="#7CC2F0" fill-opacity="0.90"/>
            </svg>"##
        }
        SvgAssetId::IconBubbleMin => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M5.5 12h13" stroke="#DDD6DF" stroke-width="1.9" stroke-linecap="round"/>
              <path d="M12 10.2 L13.4 12 L12 13.8 L10.6 12 Z" fill="#DFC086"/>
            </svg>"##
        }
        SvgAssetId::IconQuillInput => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
              <path d="M19.8 4.2 C15.2 4.6 11.1 7.6 8.6 12.6 L7.2 16.8 L11.4 15.4 C16.4 12.9 19.4 8.8 19.8 4.2 Z" stroke="#DFC086" stroke-width="1.35" stroke-linejoin="round" fill="#DFC086" fill-opacity="0.14"/>
              <path d="M18.6 5.4 L5.2 18.8" stroke="#DFC086" stroke-width="1.3" stroke-linecap="round"/>
              <circle cx="17.2" cy="17.2" r="2.1" stroke="#DFC086" stroke-width="1.1" fill="#3B66B8" fill-opacity="0.62"/>
              <circle cx="17.2" cy="17.2" r="0.8" fill="#7CC2F0"/>
            </svg>"##
        }
    }
}

/// Rasterize one SVG asset at `dpi_scale` (with 2x supersampling floor for crisp thin strokes)
/// into premultiplied BGRA8 bytes.
pub fn rasterize_svg(id: SvgAssetId, dpi_scale: f32) -> Result<RasterizedSvg, String> {
    let scale = dpi_scale.clamp(1.0, 4.0);
    let (lw, lh) = logical_size(id);
    let pw = (lw * scale).round().max(1.0) as u32;
    let ph = (lh * scale).round().max(1.0) as u32;

    let opt = Options::default();
    let tree = Tree::from_str(svg_source(id), &opt)
        .map_err(|e| format!("usvg parse failed for {id:?}: {e}"))?;

    let mut pixmap = Pixmap::new(pw, ph)
        .ok_or_else(|| format!("tiny-skia Pixmap allocation failed ({pw}x{ph})"))?;

    let svg_size = tree.size();
    let sx = pw as f32 / svg_size.width().max(1.0);
    let sy = ph as f32 / svg_size.height().max(1.0);
    let transform = Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // tiny-skia stores premultiplied RGBA8; Direct2D DXGI_FORMAT_B8G8R8A8_UNORM expects premultiplied BGRA8.
    let mut bgra = pixmap.take();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    Ok(RasterizedSvg {
        id,
        width: pw,
        height: ph,
        bgra,
    })
}

/// Rasterize the complete Wandering Witch UI SVG set once for the given physical DPI scale.
pub fn rasterize_all_svg_assets(dpi_scale: f32) -> Result<Vec<RasterizedSvg>, String> {
    let mut out = Vec::with_capacity(ALL_SVG_ASSETS.len());
    for &id in ALL_SVG_ASSETS {
        out.push(rasterize_svg(id, dpi_scale)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_wandering_witch_svg_assets_rasterize_cleanly_at_hidpi() {
        let sprites = rasterize_all_svg_assets(1.5).expect("all SVGs should parse and rasterize");
        assert_eq!(sprites.len(), ALL_SVG_ASSETS.len());
        for sprite in &sprites {
            assert!(sprite.width > 0 && sprite.height > 0);
            assert_eq!(sprite.bgra.len(), (sprite.width * sprite.height * 4) as usize);
            let opaque_pixels = sprite
                .bgra
                .chunks_exact(4)
                .filter(|px| px[3] > 0)
                .count();
            assert!(
                opaque_pixels > 0,
                "SVG asset {:?} rasterized completely empty",
                sprite.id
            );
            // Verify premultiplied invariant (B, G, R <= A)
            for px in sprite.bgra.chunks_exact(4) {
                assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
            }
        }
    }
}
