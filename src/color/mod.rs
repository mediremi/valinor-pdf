//! Colour management for PDF rendering and image extraction.
//!
//! PDF (ISO 32000-1:2008) permits colour to be specified in a variety of
//! colour spaces — device-dependent (`DeviceGray`, `DeviceRGB`,
//! `DeviceCMYK`) and device-independent (`CalGray`, `CalRGB`, `Lab`,
//! `ICCBased`). Per §8.6.5.5 a conforming reader *shall* support the
//! ICC specification version required by the PDF version it claims to
//! accept (PDF 1.7 requires ICC.1:2004-10) and process embedded ICC
//! profiles rather than falling back to the `/Alternate` colour space
//! when the profile is understandable.
//!
//! The module is structured in four layers:
//!
//! 1. **Header parsing** — pure Rust, no dependencies. Extracts just
//!    enough from the 128-byte ICC header to decide whether we can
//!    handle a profile (version, device class, input colour space,
//!    profile connection space).
//! 2. **Rendering intent** — PDF-spec names → CMM-friendly enum. Used
//!    everywhere a colour conversion is performed (images, text, vector
//!    rendering). Default per §8.6.5.8 is `RelativeColorimetric`.
//! 3. **Backend abstraction** — see [`backend`]. Two CMMs ship behind
//!    feature flags: `icc-qcms` (pure-Rust default) and `icc-lcms2`
//!    (press-grade, opt-in C dep). Call sites in this module dispatch
//!    through [`backend::ActiveIccBackend`] so the rest of the codebase
//!    never imports qcms or lcms2 directly.
//! 4. **Transforms** — [`Transform`] (source-profile → sRGB) and
//!    [`CmykRetargetTransform`] (CMYK → CMYK retargeting via the
//!    destination profile's BToA, when the active backend supports
//!    it). The `convert_*` methods on `Transform` fall back to the
//!    process-ink model ([`cmyk_to_rgb`]) when no CMM is linked in, so
//!    downstream callers invoke the same surface regardless of build
//!    configuration.

#![forbid(unsafe_code)]

pub mod backend;
pub(crate) mod space;

use std::sync::Arc;

use backend::{ActiveIccBackend, IccBackend, TransformFlags};

/// PDF rendering intents, per ISO 32000-1:2008 §8.6.5.8 Table 70.
///
/// Specified on image XObjects (`/Intent`), in the graphics state
/// (`/RI` or via the `ri` operator), and implicitly wherever CIE-based
/// colour values must be reconciled with an output device's gamut.
///
/// Per §8.6.5.8: "If a conforming reader does not recognize the
/// specified name, it shall use the RelativeColorimetric intent by
/// default."
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum RenderingIntent {
    /// Preserve perceptual relationships; may modify in-gamut colours
    /// to maintain their relationship with out-of-gamut colours.
    Perceptual,
    /// Default per ISO 32000-1:2008 §8.6.5.8. Map source white to
    /// destination white; preserve in-gamut colours exactly, clip
    /// out-of-gamut.
    #[default]
    RelativeColorimetric,
    /// Preserve colour saturation over precise colourimetric values.
    Saturation,
    /// No white-point adaptation; preserve absolute colourimetric
    /// values across source and destination.
    AbsoluteColorimetric,
}

/// ICC profile header (first 128 bytes, per ICC.1:2004-10 §7.2).
///
/// We parse a minimal subset — enough to decide whether a profile is
/// usable and what colour space it expects on input/output. The rest
/// of the profile (tag table, curves, LUTs) is handed verbatim to the
/// CMM when one is available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IccHeader {
    /// Profile format version, packed major.minor.bugfix from header bytes 8-11.
    pub version: u32,
    /// `deviceClass` signature (header bytes 12-15) —
    /// 'scnr', 'mntr', 'prtr', 'link', 'spac', 'abst', 'nmcl'.
    pub device_class: [u8; 4],
    /// `colorSpace` signature (header bytes 16-19) —
    /// 'GRAY', 'RGB ', 'CMYK', 'Lab ', 'XYZ ', …
    pub color_space: [u8; 4],
    /// Profile connection space (header bytes 20-23) — typically
    /// 'XYZ ' or 'Lab '.
    pub pcs: [u8; 4],
}

impl IccHeader {
    /// The ICC signature at bytes 36-39 must be 'acsp' for a valid profile.
    const ACSP: [u8; 4] = *b"acsp";

    /// Parse the 128-byte ICC header. Returns `None` if the input is
    /// too short or the `acsp` signature is missing.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 128 {
            return None;
        }
        // Validate the ICC signature — without this almost any random
        // byte sequence would be accepted as a "profile".
        let sig = [bytes[36], bytes[37], bytes[38], bytes[39]];
        if sig != Self::ACSP {
            return None;
        }
        let version = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let device_class = [bytes[12], bytes[13], bytes[14], bytes[15]];
        let color_space = [bytes[16], bytes[17], bytes[18], bytes[19]];
        let pcs = [bytes[20], bytes[21], bytes[22], bytes[23]];
        Some(Self {
            version,
            device_class,
            color_space,
            pcs,
        })
    }

    /// Number of components implied by the input colour space
    /// signature. Returns `None` for signatures we don't recognise —
    /// callers should then cross-check against the `/N` entry the PDF
    /// dictionary advertised and reject the profile if they disagree.
    pub fn input_components(&self) -> Option<u8> {
        match &self.color_space {
            b"GRAY" => Some(1),
            b"RGB " => Some(3),
            b"Lab " | b"XYZ " => Some(3),
            b"CMYK" => Some(4),
            _ => None,
        }
    }
}

/// An embedded ICC profile, ready to be handed to a colour management
/// module. The raw bytes are retained so the CMM can build its own
/// compiled transform from them; `header` is the eagerly-parsed
/// 128-byte prefix for cheap interrogation without re-parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IccProfile {
    /// Full profile bytes (post-FlateDecode). May be many hundreds of
    /// KiB for real CMYK production profiles.
    bytes: Arc<Vec<u8>>,
    /// Number of input components from the colour-space dictionary's
    /// `/N` entry. The spec mandates this match the profile header's
    /// colour-space signature; we treat the dict as authoritative when
    /// they disagree so malformed profiles can't resize downstream
    /// buffers unexpectedly.
    n_components: u8,
    header: IccHeader,
    /// [`Self::content_hash`], computed once: a transform cache looks it up
    /// for every colour converted, and hashing a profile of hundreds of KiB
    /// each time cost more than the conversion.
    hash: u64,
}

impl IccProfile {
    /// Parse profile bytes, cross-checking the dictionary's declared
    /// component count against the header's colour-space signature.
    /// Returns `None` if the header is invalid or the component counts
    /// contradict each other.
    pub fn parse(bytes: Vec<u8>, declared_n: u8) -> Option<Self> {
        let header = IccHeader::parse(&bytes)?;
        // Cross-check: the header's colorSpace signature must imply the
        // same component count the PDF dict said. PDF 32000-1 §8.6.5.5:
        // "N shall match the number of components actually in the ICC
        // profile." Reject mismatches instead of guessing.
        if let Some(hdr_n) = header.input_components() {
            if hdr_n != declared_n {
                return None;
            }
        }
        let hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            bytes.hash(&mut h);
            h.finish()
        };
        Some(Self {
            bytes: Arc::new(bytes),
            n_components: declared_n,
            header,
            hash,
        })
    }

    /// Input component count (1, 3, or 4) as declared by the PDF
    /// dictionary and cross-checked against the profile header.
    pub fn n_components(&self) -> u8 {
        self.n_components
    }

    /// Hash the profile bytes for use as a transform-cache key. Two
    /// profiles with identical bytes produce identical compiled
    /// transforms, so this is sufficient.
    pub fn content_hash(&self) -> u64 {
        self.hash
    }
}

/// A compiled source-profile → sRGB transform for a given intent.
///
/// Inner representation is whatever [`backend::ActiveIccBackend`]
/// resolves to at compile time: real qcms or lcms2 work when the
/// matching feature is enabled, otherwise the transform is a thin
/// wrapper around the process-ink model ([`cmyk_to_rgb`]) so
/// the API stays the same whether or not a CMM is linked in.
pub struct Transform {
    /// The profile we compiled from (kept for diagnostics / re-use).
    source_profile: Arc<IccProfile>,
    intent: RenderingIntent,
    /// Cached source-component count, so the no-CMM fallback path
    /// doesn't dereference `source_profile.n_components()` on every
    /// per-pixel call.
    source_components: u8,
    inner: Option<<ActiveIccBackend as IccBackend>::SrgbTransform>,
}

impl Transform {
    /// Build a source→sRGB transform for the given profile and intent.
    /// When a backend is linked in (qcms or lcms2), the embedded
    /// profile is compiled into a real colourimetric transform;
    /// otherwise the transform is a thin wrapper around the process-ink
    /// fallback ([`cmyk_to_rgb`]).
    ///
    /// Per-page caching of the compiled transform lives on
    /// `crate::rendering::resolution::IccTransformCache`; this method
    /// is the underlying builder the cache calls into on a miss.
    pub fn new_srgb_target(profile: Arc<IccProfile>, intent: RenderingIntent) -> Self {
        let n = profile.n_components();
        let inner = <ActiveIccBackend as IccBackend>::build_srgb_transform(
            &profile,
            intent,
            TransformFlags::press_default(),
        );
        Self {
            source_profile: profile,
            intent,
            source_components: n,
            inner,
        }
    }

    /// Convert one CMYK sample to RGB. With a real CMM transform
    /// available this runs the CMM; otherwise it falls back to the
    /// process-ink model ([`cmyk_to_rgb`]).
    pub fn convert_cmyk_pixel(&self, c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
        if let Some(holder) = &self.inner {
            if self.source_components == 4 {
                if let Some(rgb) =
                    <ActiveIccBackend as IccBackend>::convert_cmyk_pixel(holder, [c, m, y, k])
                {
                    return rgb;
                }
            }
        }
        crate::extractors::images::cmyk_pixel_to_rgb(c, m, y, k)
    }

    /// Whether a real ICC transform is in play (vs the process-ink fallback).
    pub fn has_cmm(&self) -> bool {
        self.inner.is_some()
    }
}

impl std::fmt::Debug for Transform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transform")
            .field("intent", &self.intent)
            .field("profile_bytes", &self.source_profile.bytes.len())
            .field("n_components", &self.source_components)
            .field("cmm_live", &self.has_cmm())
            .field("backend", &backend::active_backend_name())
            .finish()
    }
}

/// sRGB of each corner of the DeviceCMYK unit cube, indexed `c<<3 | m<<2 | y<<1 | k`.
///
/// DeviceCMYK is a *device* space (ISO 32000-1 s8.6.4.4): it names ink coverages, and the
/// colour is what those inks actually look like. 100% cyan is `#00ADEF`, not `#00FFFF`;
/// 100% K is `#231F20`, not `#000000`. The naive complement (and the cruder additive
/// `1-(c+k)`) assume mathematically pure subtractive primaries, which no real ink is.
const CMYK_CORNERS: [[f32; 3]; 16] = [
    [1.0, 1.0, 1.0],          // 0000 paper
    [0.1373, 0.1216, 0.1255], // 000K
    [1.0, 0.9490, 0.0],       // 00Y0 yellow
    [0.1098, 0.1020, 0.0],    // 00YK
    [0.9255, 0.0, 0.5490],    // 0M00 magenta
    [0.1412, 0.0, 0.0],       // 0M0K
    [0.9294, 0.1098, 0.1412], // 0MY0 red
    [0.1333, 0.0, 0.0],       // 0MYK
    [0.0, 0.6784, 0.9373],    // C000 cyan
    [0.0, 0.0588, 0.1412],    // C00K
    [0.0, 0.6510, 0.3137],    // C0Y0 green
    [0.0, 0.0745, 0.0],       // C0YK
    [0.1804, 0.1922, 0.5725], // CM00 blue
    [0.0, 0.0, 0.0078],       // CM0K
    [0.2118, 0.2118, 0.2235], // CMY0 composite black
    [0.0, 0.0, 0.0],          // CMYK registration
];

/// A CalRGB colour space's `/Gamma` and `/Matrix` (ISO 32000-1:2008
/// §8.6.5.3, Table 64), their defaults filled in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CalRgb {
    /// `[GR GG GB]`, default `[1 1 1]`.
    pub gamma: [f32; 3],
    /// `[XA YA ZA XB YB ZB XC YC ZC]`, default the identity.
    pub matrix: [f32; 9],
    /// `/WhitePoint` `[XW YW ZW]` (required; D65 when it cannot be read).
    pub white: [f32; 3],
    /// `/BlackPoint` `[XB YB ZB]`, default `[0 0 0]`.
    pub black: [f32; 3],
}

impl CalRgb {
    /// Read the parameters from a CalRGB dictionary; a missing or malformed
    /// entry takes its default.
    pub(crate) fn from_dict(
        dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
    ) -> Self {
        fn nums<const N: usize>(
            dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
            key: &str,
        ) -> Option<[f32; N]> {
            let v: Vec<f32> = dict?
                .get(key)?
                .as_array()?
                .iter()
                .filter_map(|o| {
                    o.as_real()
                        .map(|r| r as f32)
                        .or_else(|| o.as_integer().map(|i| i as f32))
                })
                .collect();
            v.try_into().ok()
        }
        Self {
            gamma: nums(dict, "Gamma").unwrap_or([1.0; 3]),
            matrix: nums(dict, "Matrix").unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            white: nums(dict, "WhitePoint")
                .filter(|w: &[f32; 3]| w.iter().all(|v| v.is_finite() && *v > 0.0))
                .unwrap_or(D65_WHITE),
            black: black_point(dict),
        }
    }

    /// §8.6.5.3: A = a^GR, B = b^GG, C = c^GB, then the matrix takes A, B, C
    /// to X, Y, Z relative to the space's white point, which is carried to
    /// D65, sRGB's white, so the space's white paints white.
    pub(crate) fn to_xyz(&self, a: f32, b: f32, c: f32) -> (f32, f32, f32) {
        let ag = a.max(0.0).powf(self.gamma[0]);
        let bg = b.max(0.0).powf(self.gamma[1]);
        let cg = c.max(0.0).powf(self.gamma[2]);
        let m = &self.matrix;
        let xyz = (
            m[0] * ag + m[3] * bg + m[6] * cg,
            m[1] * ag + m[4] * bg + m[7] * cg,
            m[2] * ag + m[5] * bg + m[8] * cg,
        );
        adapt_to_d65(compensate_black_point(xyz, self.black, self.white), self.white)
    }
}

/// A CalGray colour space's `/Gamma` and `/WhitePoint` (ISO 32000-1:2008
/// §8.6.5.2, Table 63), their defaults filled in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CalGray {
    /// `/Gamma`, default 1.
    pub gamma: f32,
    /// `/WhitePoint` `[XW YW ZW]` (required; D65 when it cannot be read).
    pub white: [f32; 3],
    /// `/BlackPoint` `[XB YB ZB]`, default `[0 0 0]`.
    pub black: [f32; 3],
}

impl CalGray {
    /// Read the parameters from a CalGray dictionary.
    pub(crate) fn from_dict(
        dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
    ) -> Self {
        let num = |o: &crate::object::Object| {
            o.as_real()
                .map(|r| r as f32)
                .or_else(|| o.as_integer().map(|i| i as f32))
        };
        let gamma = dict
            .and_then(|d| d.get("Gamma"))
            .and_then(num)
            .filter(|g| g.is_finite() && *g > 0.0)
            .unwrap_or(1.0);
        let white = dict
            .and_then(|d| d.get("WhitePoint"))
            .and_then(|w| w.as_array())
            .and_then(|a| {
                let v: Vec<f32> = a.iter().filter_map(num).collect();
                <[f32; 3]>::try_from(v).ok()
            })
            .filter(|w| w.iter().all(|v| v.is_finite() && *v > 0.0))
            .unwrap_or(D65_WHITE);
        Self {
            gamma,
            white,
            black: black_point(dict),
        }
    }

    /// §8.6.5.2: X = XW · A^G, Y = YW · A^G, Z = ZW · A^G, carried to D65.
    pub(crate) fn to_xyz(&self, a: f32) -> (f32, f32, f32) {
        let ag = a.clamp(0.0, 1.0).powf(self.gamma);
        let [xw, yw, zw] = self.white;
        let xyz = compensate_black_point((xw * ag, yw * ag, zw * ag), self.black, self.white);
        adapt_to_d65(xyz, self.white)
    }
}

/// The default `/WhitePoint` a Lab space takes when its own is unusable
/// (D65, Table 65's customary white).
pub(crate) const LAB_DEFAULT_WHITE: [f32; 3] = [0.9505, 1.0, 1.0890];

/// A Lab colour space's parameters (§8.6.5.4, Table 65): its white and black
/// points and the `/Range` of a* and b*. Every reader of a Lab colour — a
/// fill, a text or path colour, an image sample, an Indexed palette entry —
/// converts it through this one struct.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lab {
    pub white: [f32; 3],
    pub black: [f32; 3],
    /// `[amin amax bmin bmax]`, default `[-100 100 -100 100]`.
    pub range: [f32; 4],
}

impl Lab {
    /// Read the parameters from a Lab dictionary; absent or unusable entries
    /// take their defaults (an unusable white point is reported).
    pub(crate) fn from_dict(
        dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
    ) -> Self {
        Self {
            white: lab_white_point(dict),
            black: black_point(dict),
            range: lab_range(dict),
        }
    }

    /// The sRGB colour of `L* a* b*` in this space. §8.6.5.1: components
    /// outside their ranges — L* 0 to 100, a* and b* the `/Range` — are
    /// "adjusted to the nearest valid value without error indication".
    pub(crate) fn to_srgb(&self, l: f32, a: f32, b: f32) -> (f32, f32, f32) {
        let [amin, amax, bmin, bmax] = self.range;
        lab_to_srgb(
            l.clamp(0.0, 100.0),
            a.clamp(amin, amax),
            b.clamp(bmin, bmax),
            self.white,
            self.black,
        )
    }
}

/// CIE L*a*b* to sRGB against `white` (§8.6.5.4): `M = (L* + 16) / 116`,
/// `L_X = M + a*/500`, `L_Z = M − b*/200` through the inverse of the CIE
/// lightness function, scaled by the white point, black-point compensated,
/// carried from the space's white to sRGB's D65 (Bradford) and encoded.
/// The components are taken as given; [`Lab::to_srgb`] clips them first.
pub(crate) fn lab_to_srgb(
    l: f32,
    a: f32,
    b: f32,
    white: [f32; 3],
    black: [f32; 3],
) -> (f32, f32, f32) {
    fn inv_f(t: f32) -> f32 {
        let cutoff = 6.0_f32 / 29.0;
        if t > cutoff {
            t * t * t
        } else {
            3.0 * cutoff * cutoff * (t - 4.0 / 29.0)
        }
    }
    let m = (l + 16.0) / 116.0;
    let l_x = m + a / 500.0;
    let l_z = m - b / 200.0;
    let xyz = (white[0] * inv_f(l_x), white[1] * inv_f(m), white[2] * inv_f(l_z));
    let (x, y, z) = adapt_to_d65(compensate_black_point(xyz, black, white), white);
    xyz_to_srgb(x, y, z)
}

/// The `/WhitePoint` of a Lab dictionary (Table 65): `[Xw Yw Zw]` with
/// Xw > 0, Yw = 1 and Zw > 0, all required.
///
/// An entry that is missing, is not three numbers or breaks those bounds
/// cannot name a white, so [`LAB_DEFAULT_WHITE`] is used in its place and a
/// structured warning says so (once per distinct entry).
pub(crate) fn lab_white_point(
    dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
) -> [f32; 3] {
    use crate::object::Object;
    let num = |o: &Object| {
        o.as_real()
            .map(|r| r as f32)
            .or_else(|| o.as_integer().map(|i| i as f32))
    };
    let entry = dict.and_then(|d| d.get("WhitePoint"));
    let parsed = entry
        .and_then(|o| o.as_array())
        .filter(|a| a.len() == 3)
        .and_then(|a| Some([num(&a[0])?, num(&a[1])?, num(&a[2])?]));
    match parsed {
        Some([xw, yw, zw]) if xw > 0.0 && zw > 0.0 && (yw - 1.0).abs() < 1e-4 => [xw, yw, zw],
        _ => {
            // Sampled per pixel by a Lab shading, so the message is built and
            // logged once per distinct white point until the sink is drained.
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            match entry {
                None => 0u8.hash(&mut hasher),
                Some(Object::Array(items)) => {
                    1u8.hash(&mut hasher);
                    items.len().hash(&mut hasher);
                    for item in items.iter().take(8) {
                        num(item).map(f32::to_bits).hash(&mut hasher);
                    }
                },
                Some(_) => 2u8.hash(&mut hasher),
            }
            crate::extractors::warnings::push_global_warning_once(hasher.finish(), || {
                let message = format!(
                    "a Lab colour space's /WhitePoint {entry:?} is not [Xw 1 Zw] with Xw and Zw \
                     positive; the default D65 white is used"
                );
                log::warn!("{message}");
                crate::extractors::warnings::Warning {
                    category: crate::extractors::warnings::WarningCategory::SpecViolation,
                    page: None,
                    message,
                }
            });
            LAB_DEFAULT_WHITE
        },
    }
}

/// Table 65's `/Range` for a Lab dictionary: `[amin amax bmin bmax]`,
/// "Default value: [-100 100 -100 100]". Each pair is a range only when both
/// ends are finite and ordered; one that is not (`[10 -10]`, a NaN) is as
/// unusable as a missing entry and takes its default, so that clamping to it
/// cannot panic.
pub(crate) fn lab_range(
    dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
) -> [f32; 4] {
    use crate::object::Object;
    const DEFAULT: [f32; 4] = [-100.0, 100.0, -100.0, 100.0];
    let Some(arr) = dict
        .and_then(|d| d.get("Range"))
        .and_then(|o| o.as_array())
        .filter(|a| a.len() >= 4)
    else {
        return DEFAULT;
    };
    let v = |i: usize| -> Option<f32> {
        match &arr[i] {
            Object::Integer(n) => Some(*n as f32),
            Object::Real(r) => Some(*r as f32),
            _ => None,
        }
    };
    let pair = |lo: Option<f32>, hi: Option<f32>, fallback: [f32; 2]| match (lo, hi) {
        (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() && lo <= hi => [lo, hi],
        _ => fallback,
    };
    let [amin, amax] = pair(v(0), v(1), [DEFAULT[0], DEFAULT[1]]);
    let [bmin, bmax] = pair(v(2), v(3), [DEFAULT[2], DEFAULT[3]]);
    [amin, amax, bmin, bmax]
}

/// A CalGray, CalRGB or Lab dictionary's `/BlackPoint` (Tables 63–65),
/// default `[0 0 0]`; an entry that is not three non-negative numbers is the
/// default.
pub(crate) fn black_point(
    dict: Option<&std::collections::HashMap<String, crate::object::Object>>,
) -> [f32; 3] {
    dict.and_then(|d| d.get("BlackPoint"))
        .and_then(|b| b.as_array())
        .and_then(|a| {
            let v: Vec<f32> = a
                .iter()
                .filter_map(|o| {
                    o.as_real()
                        .map(|r| r as f32)
                        .or_else(|| o.as_integer().map(|i| i as f32))
                })
                .collect();
            <[f32; 3]>::try_from(v).ok()
        })
        .filter(|b| b.iter().all(|v| v.is_finite() && *v >= 0.0))
        .unwrap_or([0.0; 3])
}

/// Tables 63–65: the space's diffuse black point `black` is the output's
/// black. Each tristimulus value is scaled so the black point goes to zero
/// and the white point stays put: X' = (X − XB) · XW / (XW − XB). A black
/// point not below the white in every component cannot be mapped and is
/// ignored, as is the default `[0 0 0]`.
pub(crate) fn compensate_black_point(
    (x, y, z): (f32, f32, f32),
    black: [f32; 3],
    white: [f32; 3],
) -> (f32, f32, f32) {
    if black == [0.0; 3] || (0..3).any(|i| black[i] >= white[i]) {
        return (x, y, z);
    }
    let scale = |v: f32, i: usize| (v - black[i]) * white[i] / (white[i] - black[i]);
    (scale(x, 0), scale(y, 1), scale(z, 2))
}

/// The D65 white point, sRGB's reference white, in CIE XYZ.
pub(crate) const D65_WHITE: [f32; 3] = [0.950_47, 1.0, 1.088_83];

/// Carry a colour from the white point `white` to D65 (Bradford chromatic
/// adaptation): the cone responses are scaled by the ratio of the two
/// whites'. The identity when `white` is D65.
pub(crate) fn adapt_to_d65((x, y, z): (f32, f32, f32), white: [f32; 3]) -> (f32, f32, f32) {
    const M: [[f32; 3]; 3] = [
        [0.8951, 0.2664, -0.1614],
        [-0.7502, 1.7135, 0.0367],
        [0.0389, -0.0685, 1.0296],
    ];
    const M_INV: [[f32; 3]; 3] = [
        [0.986_993, -0.147_054, 0.159_963],
        [0.432_305, 0.518_360, 0.049_291],
        [-0.008_529, 0.040_043, 0.968_487],
    ];
    if white == D65_WHITE {
        return (x, y, z);
    }
    let mul = |m: &[[f32; 3]; 3], v: [f32; 3]| {
        [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
    };
    let src = mul(&M, white);
    let dst = mul(&M, D65_WHITE);
    if src.iter().any(|v| v.abs() < 1e-6) {
        return (x, y, z);
    }
    let cone = mul(&M, [x, y, z]);
    let scaled = [0, 1, 2].map(|i| cone[i] * dst[i] / src[i]);
    let [x, y, z] = mul(&M_INV, scaled);
    (x, y, z)
}

/// CIE XYZ to linear sRGB (D65 primaries), before the transfer curve.
pub(crate) fn xyz_to_linear_srgb(x: f32, y: f32, z: f32) -> (f32, f32, f32) {
    (
        3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
        -0.969_266 * x + 1.8760108 * y + 0.041_556 * z,
        0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
    )
}

/// CIE XYZ to sRGB (D65 primaries, the sRGB transfer curve), each channel
/// clamped to 0..1.
pub(crate) fn xyz_to_srgb(x: f32, y: f32, z: f32) -> (f32, f32, f32) {
    let (r, g, b) = xyz_to_linear_srgb(x, y, z);
    fn gamma_compress(u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        if u <= 0.0031308 {
            12.92 * u
        } else {
            1.055 * u.powf(1.0 / 2.4) - 0.055
        }
    }
    (gamma_compress(r), gamma_compress(g), gamma_compress(b))
}

/// Convert a DeviceCMYK colour to sRGB, by tetralinear interpolation between the
/// process-ink corners of the CMYK cube.
///
/// Each component is an ink coverage in `0.0..=1.0`; values outside that range are
/// clamped. The returned `(r, g, b)` are likewise in `0.0..=1.0`.
///
/// This replaces the `1 - (c + k)` approximation, which treats the inks as
/// mathematically pure subtractive primaries and so renders 100% K as pure black and
/// 100% cyan as `#00FFFF`. Verified against a rendered swatch set - single-ink ramps,
/// the K ramp and interior mixes - to within 1/255 across the gamut.
///
/// **A deliberate departure from ISO 32000-1:2008 §10.3.5**, which gives that
/// formula (`red = 1.0 − min(1.0, cyan + black)`). It is the conversion between
/// device spaces a reader performs for an output device, and §10.3.1 leaves the
/// device's colour reproduction to the reader; on a display it paints process
/// colours no press produces. Displaying readers do not use it either: pdf.js
/// fits a polynomial to a press profile, pdfium interpolates a measured table,
/// and MuPDF converts through a CMYK ICC profile. This model is the one
/// conversion for every DeviceCMYK path without a CMM — fills, strokes, text,
/// shadings and images — so a colour reads the same wherever it is drawn.
///
/// ```
/// use crate::color::cmyk_to_rgb;
///
/// // The K ink is #231F20, not #000000 - the case that matters most, since print
/// // PDFs set body text with `0 0 0 1 k`.
/// let (r, g, b) = cmyk_to_rgb(0.0, 0.0, 0.0, 1.0);
/// assert_eq!(
///     [
///         (r * 255.0).round() as u8,
///         (g * 255.0).round() as u8,
///         (b * 255.0).round() as u8
///     ],
///     [0x23, 0x1F, 0x20]
/// );
///
/// // No ink at all is the paper.
/// let (r, g, b) = cmyk_to_rgb(0.0, 0.0, 0.0, 0.0);
/// assert_eq!((r, g, b), (1.0, 1.0, 1.0));
/// ```
pub fn cmyk_to_rgb(c: f32, m: f32, y: f32, k: f32) -> (f32, f32, f32) {
    let (c, m, y, k) = (c.clamp(0.0, 1.0), m.clamp(0.0, 1.0), y.clamp(0.0, 1.0), k.clamp(0.0, 1.0));
    let mut acc = [0.0f32; 3];
    for (i, corner) in CMYK_CORNERS.iter().enumerate() {
        let w = if i & 8 != 0 { c } else { 1.0 - c }
            * if i & 4 != 0 { m } else { 1.0 - m }
            * if i & 2 != 0 { y } else { 1.0 - y }
            * if i & 1 != 0 { k } else { 1.0 - k };
        if w == 0.0 {
            continue;
        }
        for j in 0..3 {
            acc[j] += w * corner[j];
        }
    }
    (acc[0].clamp(0.0, 1.0), acc[1].clamp(0.0, 1.0), acc[2].clamp(0.0, 1.0))
}

#[cfg(test)]
#[path = "_tests/mod__tests.rs"]
mod tests;
