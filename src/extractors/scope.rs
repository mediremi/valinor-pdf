//! What the names in a drawing stand for.
//!
//! A page, form or stamp with resources of its own has a scope: those resources
//! and the fonts they name. A name that they don't have is looked for in the
//! scope of what draws it, and so on out to the page's, as other readers do
//! though ISO 32000-1 (7.8.3) has each form name all that it uses.

use crate::extractors::text_color::ColorSpacePlan;
use crate::fonts::FontInfo;
use crate::object::{Object, ObjectRef};
use std::collections::HashMap;
use std::sync::Arc;

/// Nothing in it comes from another scope, so a font is what the resources
/// say wherever they're used, and the same on each page.
#[derive(Debug, Default)]
pub(super) struct Scope {
    /// Shared with the document's object cache.
    pub(super) resources: Option<Arc<Object>>,
    /// The form whose resources they are, by the name it's drawn by, for what's
    /// said of a font that can't be read.
    pub(super) form: Option<String>,
    /// Whether their fonts are still to be read, as what's drawn in it may not
    /// use any.
    pub(super) has_unread_fonts: bool,
    /// The fonts that are built, by name.
    pub(super) fonts: HashMap<String, Arc<FontInfo>>,
    /// Fonts that no content has selected yet: each is built when one first
    /// does, and then moves to `fonts`. A page names fonts it may never use.
    pub(super) pending_fonts: HashMap<String, ObjectRef>,
    /// Bumped whenever `pending_fonts` changes, so that they're listed again
    /// only then.
    pub(super) pending_version: u64,
    /// The last listing of `pending_fonts`, each with its `/BaseFont`, and the
    /// version it was made at.
    pub(super) named_listing: Option<(u64, Arc<Vec<(String, String)>>)>,
    /// The name that the resources give each font that a graphics state sets,
    /// or `None` when they give it none.
    pub(super) ext_gstate_font_names: HashMap<ObjectRef, Option<String>>,
    /// The object that each name of an XObject stands for.
    pub(super) xobject_refs: HashMap<String, Option<ObjectRef>>,
    pub(super) color_space_plans: HashMap<String, Option<Arc<ColorSpacePlan>>>,
    /// The transform a DeviceCMYK colour goes through (`None` inside: the ink
    /// model).
    pub(super) device_cmyk_transform: Option<Option<Arc<crate::color::Transform>>>,
    /// How many scopes are outside the one that has each name that this one
    /// doesn't, by the list it's in, or `None` if none of them has it. They
    /// stay as they are while this one is open, and a long chain of them
    /// is only followed once for each name.
    pub(super) found_outside: HashMap<&'static str, HashMap<String, Option<usize>>>,
}
