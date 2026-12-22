//! The context a colour is resolved in: the document, the page's colour
//! spaces and Default* substitutes, the CMYK output intent, the rendering
//! intent, and the caches that let a page's paints share compiled ICC
//! transforms, parsed profiles and prepared tint transforms.
//!
//! All the cross-cutting state the resolver needs lives here:
//! - The document handle, for object resolution (tint-transform streams,
//!   ICC profiles, function dictionaries).
//! - The page's resolved colour-space dictionary, so `Spaced` logical
//!   colours can be evaluated against the spaces the resource map declared.
//! - The document `/OutputIntents` CMYK profile, when present, so CMYK
//!   paint (and `/Separation` / `/DeviceN` alternates that land in
//!   `/DeviceCMYK`) converts through the press-target ICC profile instead of
//!   the process-ink fallback (ISO 32000-1:2008 §14.11.5).
//! - The active graphics-state rendering intent (§10.7.3 `/RI`) so every
//!   ICC conversion is dispatched to the matching intent.
//! - Page-level `/DefaultGray` / `/DefaultRGB` / `/DefaultCMYK` colour-
//!   space overrides (§8.6.5.6).
//!
//! The context is a struct of borrows so that a caller can build it once per
//! page (or once per Form XObject scope) and hand it to every resolution
//! without per-colour allocation.

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::cache::MutexExt;
use std::collections::HashMap;
use std::sync::Arc;

use crate::color::{IccProfile, RenderingIntent, Transform};
use crate::document::PdfDocument;
use crate::object::Object;

/// Per-page cache of compiled qcms transforms.
///
/// The cache is n_components-agnostic at the storage level: its key is
/// `(profile.content_hash(), intent)`, so the same instance serves N=1
/// (Gray TRC) profiles routed through `/DefaultGray`, N=3 (RGB) profiles
/// routed through `/DefaultRGB`, and N=4 (CMYK) profiles routed through
/// the document `/OutputIntents` or through embedded `/ICCBased` paint.
/// The cache was first introduced to amortise the 17⁴ CLUT precomputation
/// `qcms::Transform::new_to` runs for CMYK input — that's still its
/// dominant payoff — but every ICC arm of the resolver shares it.
///
/// Constructing a `Transform` runs `qcms::Transform::new_to` which
/// precomputes a 17⁴ = 83 521-sample CLUT for CMYK input (see
/// `qcms-0.3.0/src/transform.rs:1245-1281`). The per-pixel
/// `convert_cmyk_pixel` call is then a cheap tetrahedral interpolation
/// against the CLUT; rebuilding the transform per paint operator is
/// the perf trap. A single page can carry thousands of `k`/`f` pairs
/// emitting the same CMYK quadruple — without the cache every one of
/// those paints pays the precomputation cost. The N=3 RGB path
/// doesn't precompute a CLUT but still runs the qcms profile-build
/// overhead per Transform; caching pays back equally there.
///
/// The cache key is `(profile.content_hash(), intent)`:
///
/// * **Profile identity** — the same `Arc<IccProfile>` instance always
///   compiles to the same transform per intent, so hashing the profile
///   bytes is sufficient. The hash of the bytes incorporates the
///   colour-space signature (`'CMYK'` / `'RGB '` / `'GRAY'`) so an
///   RGB and a CMYK profile cannot share a cache entry even if they
///   happen to collide on `DefaultHasher` — and each `Transform`
///   carries its source profile's `n_components`, so callers asking
///   for the wrong conversion (`convert_rgb_buffer` on a CMYK
///   transform) fall through the n_components guard inside
///   `Transform` instead of silently mis-converting.
///   Multiple profiles can coexist on a single page when a Form
///   XObject carries its own `/ICCBased` colour space distinct from
///   the document `/OutputIntents` profile; the content-hash keying
///   separates them automatically. Two profiles with byte-identical
///   contents would collide on the cache key, but the resulting
///   transform is identical so the collision is harmless.
/// * **Rendering intent** — `qcms::Transform::new_to` takes intent as
///   a parameter; qcms 0.3.0 ignores it internally (the `_intent`
///   underscore at `transform.rs:1288`), but the cache key still
///   includes it so a future qcms upgrade that honours the parameter
///   doesn't silently share transforms across intents.
///
/// Interior mutability via `Mutex` because callers hold `&Context`
/// (the resolver is invoked through immutable references; making it
/// `&mut` would force the operator dispatcher to rewire every
/// resolver call to thread mutable borrows through the colour stage).
/// A `Mutex` rather than a `RefCell` so that a cache kept with a text
/// colour plan can sit in a graphics state that is sent between threads.
pub(crate) struct IccTransformCache {
    /// Keyed by the profile's content hash and component count (as the
    /// CMYK retarget cache below is), and the intent.
    entries: Mutex<HashMap<(u64, u8, RenderingIntent), Arc<Transform>>>,
    /// Test-support counter: every cache miss (i.e. every call that
    /// actually constructs a fresh `Transform`) increments this
    /// instance-local counter. Distinct from the global
    /// `crate::color::TRANSFORM_BUILD_COUNT` so tests can assert on
    /// per-cache hit rates without racing other parallel tests that
    /// might also build transforms.
    #[cfg(test)]
    pub(crate) build_count: AtomicUsize,
    /// Test-support counter: every `get_or_build` CALL — hit or miss —
    /// increments this counter. Hoist-correctness probes use it to
    /// distinguish "called once per paint" (hoisted) from "called once
    /// per pixel" (regressed): `build_count` alone cannot, because the
    /// per-page CMYK cache returns the same `Arc<Transform>` on every
    /// hit and the cost we're guarding against is the `content_hash`
    /// call needed to PROBE the cache, not the build itself.
    #[cfg(test)]
    pub(crate) lookup_count: AtomicUsize,
}

impl IccTransformCache {
    pub(crate) fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            #[cfg(test)]
            build_count: AtomicUsize::new(0),
            #[cfg(test)]
            lookup_count: AtomicUsize::new(0),
        }
    }

    /// Look up or build the compiled `Transform` for `(profile,
    /// intent)`. On a cache miss the closure builds the transform once
    /// and inserts it; subsequent calls return the cached
    /// `Arc<Transform>`. The borrow on `entries` is released between
    /// the `get` probe and the `insert` so the closure can re-enter
    /// the cache safely (it won't — but defensive locking shape).
    pub(crate) fn get_or_build(
        &self,
        profile: &Arc<IccProfile>,
        intent: RenderingIntent,
    ) -> Arc<Transform> {
        #[cfg(test)]
        self.lookup_count.fetch_add(1, Ordering::Relaxed);
        let key = (profile.content_hash(), profile.n_components(), intent);
        if let Some(t) = self.entries.lock_or_recover().get(&key).cloned() {
            return t;
        }
        let t = Arc::new(Transform::new_srgb_target(Arc::clone(profile), intent));
        self.entries.lock_or_recover().insert(key, Arc::clone(&t));
        #[cfg(test)]
        self.build_count.fetch_add(1, Ordering::Relaxed);
        t
    }
}

impl Default for IccTransformCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-page cache of compiled type 4 tint transforms, keyed on the program's
/// bytes.
///
/// `resolve_color` evaluates a `/Separation` or `/DeviceN` colour's tint
/// transform on every paint; a type 4 program was decoded and recompiled each
/// time, one compile per `scn` on a page of spot-colour text, while the
/// shading path prepares its function once per object. The key is
/// the program text rather than the object reference so a direct function
/// dictionary and an indirect one share an entry. A program that fails to
/// compile is not cached; the caller fails as before.
///
/// A tint transform that is an indirect object is also kept whole, prepared
/// for the shared function evaluator: a sampled function's stream decoded and
/// a stitching function's pieces prepared as they are reached, once per page
/// rather than once per paint.
pub(crate) struct TintProgramCache {
    programs: Mutex<HashMap<u64, Arc<crate::functions::Program>>>,
    prepared: Mutex<
        HashMap<crate::object::ObjectRef, Arc<crate::functions::pdf_function::PreparedFunction>>,
    >,
    /// What each indirect function gave for tints it was asked, by their bits.
    evaluated: Mutex<HashMap<(crate::object::ObjectRef, Box<[u32]>), Box<[f32]>>>,
}

/// Most function results a [`TintProgramCache`] keeps: a page's text sets few
/// tints, and one that steps through thousands (a gradient drawn in strips)
/// starts again rather than grows.
const MAX_EVALUATED_TINTS: usize = 256;

fn tint_bits(tints: &[f32]) -> Box<[u32]> {
    tints.iter().map(|t| t.to_bits()).collect()
}

impl TintProgramCache {
    pub(crate) fn new() -> Self {
        Self {
            programs: Mutex::new(HashMap::new()),
            prepared: Mutex::new(HashMap::new()),
            evaluated: Mutex::new(HashMap::new()),
        }
    }

    /// What the function `key` refers to gave for exactly these `tints`.
    pub(crate) fn evaluated(
        &self,
        key: crate::object::ObjectRef,
        tints: &[f32],
    ) -> Option<Vec<f32>> {
        self.evaluated
            .lock_or_recover()
            .get(&(key, tint_bits(tints)))
            .map(|out| out.to_vec())
    }

    /// Keep what the function `key` refers to gave for `tints`.
    pub(crate) fn keep_evaluated(&self, key: crate::object::ObjectRef, tints: &[f32], out: &[f32]) {
        let mut kept = self.evaluated.lock_or_recover();
        if kept.len() >= MAX_EVALUATED_TINTS {
            kept.clear();
        }
        kept.insert((key, tint_bits(tints)), out.into());
    }

    /// The prepared function for the tint transform object `key` refers to,
    /// preparing it with `prepare` on first sight.
    pub(crate) fn prepared(
        &self,
        key: crate::object::ObjectRef,
        prepare: impl FnOnce() -> crate::functions::pdf_function::PreparedFunction,
    ) -> Arc<crate::functions::pdf_function::PreparedFunction> {
        if let Some(p) = self.prepared.lock_or_recover().get(&key) {
            return Arc::clone(p);
        }
        let p = Arc::new(prepare());
        self.prepared.lock_or_recover().insert(key, Arc::clone(&p));
        p
    }

    /// The compiled program for `bytes`, compiling it on first sight.
    pub(crate) fn get_or_compile(
        &self,
        bytes: &[u8],
    ) -> crate::error::Result<Arc<crate::functions::Program>> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        let key = hasher.finish();
        if let Some(p) = self.programs.lock_or_recover().get(&key) {
            return Ok(Arc::clone(p));
        }
        let program = Arc::new(crate::functions::Program::compile(bytes)?);
        self.programs
            .lock_or_recover()
            .insert(key, Arc::clone(&program));
        Ok(program)
    }
}

impl Default for TintProgramCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-page (or per-Form XObject) context for the resolution pipeline.
///
/// Lifetime `'a` ties the context to the operator walker's owned state.
pub(crate) struct ResolutionContext<'a> {
    pub(crate) doc: &'a PdfDocument,
    /// Document `/OutputIntents` CMYK profile, when present. Consumed by
    /// `ColorResolver` for `/DeviceCMYK` paint and for `/Separation` /
    /// `/DeviceN` resolved alternates that land in `/DeviceCMYK`.
    pub(crate) output_intent_cmyk: Option<&'a Arc<IccProfile>>,
    /// The same profile, read from the document the first time a colour
    /// needs it: a caller that may convert no CMYK colour at all (a path
    /// parse that never reads its colours) does not decode and parse a
    /// profile of hundreds of kilobytes for nothing.
    pub(crate) output_intent_on_demand: Option<&'a std::sync::OnceLock<Option<Arc<IccProfile>>>>,
    /// Page-level `/DefaultGray` override (§8.6.5.6), when present.
    pub(crate) default_gray: Option<&'a Object>,
    /// Page-level `/DefaultRGB` override (§8.6.5.6), when present.
    pub(crate) default_rgb: Option<&'a Object>,
    /// Page-level `/DefaultCMYK` override (§8.6.5.6), when present.
    pub(crate) default_cmyk: Option<&'a Object>,
    /// Per-page compiled qcms transform cache. When `Some`, the
    /// colour stage looks up `(profile, intent)` in the cache before
    /// calling `Transform::new_srgb_target` — the latter precomputes
    /// an 17⁴ CLUT and dominates per-paint cost on documents that
    /// repeat the same CMYK colour. The cache is shared across every
    /// `ResolutionContext` instance built within a single page render
    /// so the operator-walker's fresh-context-per-paint pattern still
    /// amortises transform construction. `None` skips caching — the
    /// resolver builds a fresh transform per paint, which is what the
    /// unit-test paths and the `cargo test --lib` resolver tests
    /// exercise.
    pub(crate) icc_transform_cache: Option<&'a IccTransformCache>,
    /// Compiled type 4 tint transforms, shared across a page's paints.
    pub(crate) tint_program_cache: Option<&'a TintProgramCache>,
    /// When set, a colour the engine can only approximate (an unreadable
    /// profile, palette or tint transform, an undefined family) raises this
    /// flag instead of being reported, for a reader that reports colours and
    /// would rather say it has none than report the approximation.
    pub(crate) approximated: Option<&'a std::cell::Cell<bool>>,
    /// When set, the reader asks only that the colour resolves, not what it
    /// is. A colour whose value alone would need a transform built, and which
    /// cannot fail or report, comes back as a stand-in, and the flag is raised
    /// so that the result is not taken for the real one.
    pub(crate) colour_values_unread: Option<&'a std::cell::Cell<bool>>,
}

impl<'a> ResolutionContext<'a> {
    /// Build a context from the page-resource snapshot the operator walker
    /// already maintains. The walker computes `color_spaces` from
    /// `resources["ColorSpace"]` once per page; we just borrow it.
    ///
    /// Callers chain `with_output_intent` / `with_rendering_intent` /
    /// `with_defaults` to populate the colour-policy fields. The bare
    /// constructor leaves them unset so unit tests that only probe the
    /// `Device*` paths don't need to thread fixture profiles through.
    pub(crate) fn new(doc: &'a PdfDocument, _color_spaces: &'a HashMap<String, Object>) -> Self {
        Self {
            doc,
            output_intent_cmyk: None,
            output_intent_on_demand: None,
            default_gray: None,
            default_rgb: None,
            default_cmyk: None,
            icc_transform_cache: None,
            tint_program_cache: None,
            approximated: None,
            colour_values_unread: None,
        }
    }

    /// Tell the context that the reader does not read colour values (see
    /// [`Self::colour_values_unread`]).
    pub(crate) fn with_colour_values_unread(
        mut self,
        flag: Option<&'a std::cell::Cell<bool>>,
    ) -> Self {
        self.colour_values_unread = flag;
        self
    }

    /// Raise `flag` for a colour the engine can only approximate, and do not
    /// report it (see [`Self::approximated`]).
    pub(crate) fn with_approximation_flag(mut self, flag: &'a std::cell::Cell<bool>) -> Self {
        self.approximated = Some(flag);
        self
    }

    /// Attach the page's cache of compiled type 4 tint transforms; `None`
    /// compiles per call.
    pub(crate) fn with_tint_program_cache(mut self, cache: Option<&'a TintProgramCache>) -> Self {
        self.tint_program_cache = cache;
        self
    }

    /// Attach a per-page CMYK transform cache. The cache lives on
    /// `PageRenderer` (cleared per page) so transform construction is
    /// amortised across the many `ResolutionContext` instances the
    /// operator dispatcher builds inside a single render. `None`
    /// (the default) skips caching — appropriate for unit tests that
    /// only exercise a handful of conversions.
    pub(crate) fn with_icc_transform_cache(mut self, cache: Option<&'a IccTransformCache>) -> Self {
        self.icc_transform_cache = cache;
        self
    }

    /// Attach the document's CMYK output intent profile, read into `cell`
    /// from the document when a colour first needs it.
    pub(crate) fn with_output_intent_on_demand(
        mut self,
        cell: &'a std::sync::OnceLock<Option<Arc<IccProfile>>>,
    ) -> Self {
        self.output_intent_on_demand = Some(cell);
        self
    }

    /// Whether a CMYK output intent profile would convert a colour: one is
    /// attached, or the document names one (read without decoding it, when
    /// it has not been read yet).
    pub(crate) fn has_output_intent(&self) -> bool {
        if self.output_intent_cmyk.is_some() {
            return true;
        }
        match self.output_intent_on_demand {
            Some(cell) => match cell.get() {
                Some(profile) => profile.is_some(),
                None => self.doc.declares_cmyk_output_intent(),
            },
            None => false,
        }
    }

    /// Set the page-level `/DefaultGray` / `/DefaultRGB` / `/DefaultCMYK`
    /// colour-space overrides (§8.6.5.6). Each `None` means the page
    /// didn't declare that override; the colour stage then resolves the
    /// bare device family normally.
    pub(crate) fn with_defaults(
        mut self,
        gray: Option<&'a Object>,
        rgb: Option<&'a Object>,
        cmyk: Option<&'a Object>,
    ) -> Self {
        self.default_gray = gray;
        self.default_rgb = rgb;
        self.default_cmyk = cmyk;
        self
    }
}
