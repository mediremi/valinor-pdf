//! Writes some of a PDF's pages as a PDF of their own.
//!
//! It has what draws the pages and nothing else: no outline, attached files,
//! scripts, links or description. So it's made by copying what's
//! known to draw, not by leaving out what's known to do something else.

mod roles;

use crate::extractors::forms::field_flags;
use crate::notes::{self, Notes};
use crate::object::{Object, ObjectRef};
use crate::optional_content::KnownLayers;
use crate::{budget, Error, PdfDocument, Result};
use roles::{Role, LISTS};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;

type Dictionary = HashMap<String, Object>;

/// What a page has that draws it (ISO 32000-1 Table 30), besides its resources
/// and annotations.
const PAGE_KEYS: [(&str, Role); 6] = [
    ("MediaBox", Role::Plain),
    ("CropBox", Role::Plain),
    ("Rotate", Role::Plain),
    ("UserUnit", Role::Plain),
    ("Contents", Role::Content),
    ("Group", Role::Group),
];

/// What says how a form's field is drawn, itself or through its parents (Tables
/// 220, 222, 228 and 229).
const FIELD_KEYS: [&str; 5] = ["FT", "DA", "Q", "Ff", "MaxLen"];

/// A field's value (Tables 220, 222 and 231), which a reader draws if it has no
/// drawing.
const VALUE_KEYS: [&str; 5] = ["V", "Opt", "TI", "I", "DS"];

/// How many parents a field has at most.
const MAX_FIELD_PARENTS: usize = 32;

/// How many bytes a stream has at least to be worth compressing.
const LEAST_COMPRESSED: usize = 200;

/// How deep arrays and dictionaries go inside each other.
const MAX_DEPTH: usize = 64;

/// What each byte that isn't a stream's takes of the document's budget, as
/// anything that's shared can be written for each that uses it.
const BYTE_BUDGET_UNITS: usize = 50;

/// What it takes to look at a drawing once more.
const DRAWING_BUDGET_UNITS: usize = 200;

/// The pages from `first` to `last`, counting from 0.
pub(crate) fn write(document: &PdfDocument, first: usize, last: usize) -> Result<Vec<u8>> {
    let mut writer = Writer {
        document,
        out: Vec::new(),
        offsets: Vec::new(),
        numbers: HashMap::new(),
        queue: VecDeque::new(),
        hidden: document.default_off_layers(),
        layers: KnownLayers::default(),
        shown_layer: None,
        hidden_layer: None,
        makes_drawings: document.acroform_needs_appearances(),
        fields: Vec::new(),
        unwritten_fields: Vec::new(),
        borrowed: HashMap::new(),
        names: HashMap::new(),
    };
    // Readers take four bytes that aren't ASCII as a sign that it isn't text
    writer
        .out
        .extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");

    let catalog = writer.reserve();
    let tree = writer.reserve();
    let mut kids = Vec::new();
    for index in first..=last {
        let page = document.page_object(index)?;
        let page = page
            .as_dict()
            .ok_or_else(|| Error::InvalidPdf("a page isn't one".into()))?;
        let number = writer.reserve();
        let page = writer.page(index, page, tree);
        writer.object(number, &page)?;
        for (number, field) in std::mem::take(&mut writer.unwritten_fields) {
            writer.object(number, &field)?;
        }
        kids.push(reference(number));
        writer.write_queued()?;
    }

    let count = Object::Integer(kids.len() as i64);
    writer.object(
        tree,
        &dictionary([
            ("Type", name("Pages")),
            ("Kids", Object::Array(kids)),
            ("Count", count),
        ]),
    )?;
    let mut entries = vec![("Type", name("Catalog")), ("Pages", reference(tree))];
    if let Some(form) = writer.form() {
        entries.push(("AcroForm", form));
    }
    writer.write_queued()?;
    if let Some(layers) = writer.write_layers()? {
        entries.push(("OCProperties", layers));
    }
    writer.object(catalog, &dictionary(entries))?;
    writer.finish(catalog)
}

struct Writer<'a> {
    document: &'a PdfDocument,
    out: Vec<u8>,
    /// Where each object starts, from object 1.
    offsets: Vec<Option<usize>>,
    /// The number here of each object of the document that's needed, as each
    /// of the things that it is.
    numbers: HashMap<(ObjectRef, Role), usize>,
    /// Those of them that aren't written yet.
    queue: VecDeque<(ObjectRef, Role, usize)>,
    /// The layers that the document hides.
    hidden: HashSet<String>,
    layers: KnownLayers,
    /// The numbers of the only two layers here: whether something shows is
    /// worked out for the whole document, as readers don't agree on how.
    shown_layer: Option<usize>,
    hidden_layer: Option<usize>,
    /// Whether readers make the drawings of the form's fields again.
    makes_drawings: bool,
    /// The numbers of the pages' form fields.
    fields: Vec<usize>,
    unwritten_fields: Vec<(usize, Object)>,
    /// What each form, font, pattern or mask seen so far takes from the
    /// resources of what draws it, as a document's pages can share many.
    borrowed: HashMap<ObjectRef, Option<Rc<Borrowed>>>,
    /// The names in the content of each form and glyph seen so far, if it can be
    /// read.
    names: HashMap<ObjectRef, Option<Rc<HashSet<String>>>>,
}

/// A name in one of the lists in [`LISTS`]: each can have its own.
type Named = (&'static str, String);

/// `names`, each of which can be in any of the lists.
fn in_any_list(names: &HashSet<String>) -> impl Iterator<Item = Named> + '_ {
    names
        .iter()
        .flat_map(|name| LISTS.map(|(list, _)| (list, name.clone())))
}

/// What draws with resources that aren't its own needs from its user's.
#[derive(Default)]
struct Borrowed {
    /// What it names and doesn't have.
    names: HashSet<Named>,
    /// What it draws with, which can take others.
    drawings: Vec<Object>,
}

impl Writer<'_> {
    fn reserve(&mut self) -> usize {
        self.offsets.push(None);
        self.offsets.len()
    }

    /// `page` with only what draws it.
    fn page(&mut self, index: usize, page: &Dictionary, tree: usize) -> Object {
        let mut kept = self.only(page, &PAGE_KEYS);
        let notes: Vec<Dictionary> = self.notes(index, page);
        if let Some(resources) = self.resolved(page.get("Resources")) {
            let names = self.names_of_page(index, page);
            let drawings = notes
                .iter()
                .filter_map(|note| notes::drawing(self.document, note))
                .map(Object::Reference)
                .collect();
            let resources = self.resources(&resources, names.as_ref(), drawings);
            kept.insert("Resources".into(), resources);
        }
        let notes: Vec<Object> = notes.iter().map(|note| self.annotation(note)).collect();
        if !notes.is_empty() {
            kept.insert("Annots".into(), Object::Array(notes));
        }
        // Required, but a reader does without them, as the one that made
        // the file may have
        kept.entry("Resources".into())
            .or_insert_with(|| dictionary([]));
        if !self.document.has_media_box(page) {
            let letter = Object::Array([0, 0, 612, 792].map(Object::Integer).to_vec());
            kept.insert("MediaBox".into(), letter);
        }
        kept.insert("Type".into(), name("Page"));
        kept.insert("Parent".into(), reference(tree));
        Object::Dictionary(kept)
    }

    /// The annotations that are seen on a page.
    fn notes(&self, index: usize, page: &Dictionary) -> Vec<Dictionary> {
        let Some(Object::Array(annotations)) = self.resolved(page.get("Annots")) else {
            return Vec::new();
        };
        let mut notes = Notes::of(self.document, index);
        // One that's listed again is drawn over itself
        let mut listed = HashSet::new();
        annotations
            .iter()
            .filter(|note| note.as_reference().is_none_or(|of| listed.insert(of)))
            .filter_map(|note| match self.resolved(Some(note))? {
                Object::Dictionary(note) => notes.seen(&note).is_some().then_some(note),
                _ => None,
            })
            .collect()
    }

    /// `resources` with only what's used of them: by a content that has `names`,
    /// or by what's drawn with it, which should have all that it draws with, but
    /// readers look here for what it doesn't. The pages and forms of a document
    /// can share a list of everything in it, and one page would bring the
    /// images of all. It keeps them all if some of what may use them can't be
    /// read, as when it's too long.
    fn resources(
        &mut self,
        resources: &Object,
        names: Option<&HashSet<String>>,
        drawings: Vec<Object>,
    ) -> Object {
        let Some(resources) = resources.as_dict() else {
            return dictionary([]);
        };
        let lists: Vec<(&'static str, Role, Arc<Object>)> = LISTS
            .into_iter()
            .filter_map(|(kind, role)| {
                let list = self.shared(resources.get(kind)?)?;
                list.as_dict()?;
                Some((kind, role, list))
            })
            .collect();
        let used = names.and_then(|names| self.used(&lists, names, drawings));
        let mut kept = Dictionary::new();
        for (kind, role, list) in &lists {
            let list = list.as_dict().unwrap();
            budget::spend(2 * DRAWING_BUDGET_UNITS * list.len());
            let list = in_order(list);
            let list: Vec<(&String, &Object)> = list
                .filter(|(name, _)| {
                    let used = used.as_ref();
                    // Used in place of the plain ones, without being named
                    let is_default = *kind == "ColorSpace" && name.starts_with("Default");
                    is_default || used.is_none_or(|used| used.contains(&(*kind, (*name).clone())))
                })
                .collect();
            let mut entries = Dictionary::new();
            for (name, value) in list {
                if let Some(value) = self.resource(*role, value) {
                    entries.insert(name.clone(), value);
                }
            }
            if !entries.is_empty() {
                kept.insert(kind.to_string(), Object::Dictionary(entries));
            }
        }
        Object::Dictionary(kept)
    }

    /// Something in a list of resources, or `None` if it's not seen.
    fn resource(&mut self, role: Role, value: &Object) -> Option<Object> {
        match role {
            Role::Drawing => {
                let drawing = self.shared(value)?;
                let layer = drawing.as_dict().and_then(|drawing| drawing.get("OC"));
                let is_hidden = layer.is_some_and(|layer| self.hides(layer));
                (!is_hidden).then(|| self.copy(value, role, 0))
            },
            Role::Properties => {
                let properties = self.shared(value)?;
                let properties = properties.as_dict()?;
                if self.hides(value) {
                    let number = self.hidden_layer.unwrap_or_else(|| self.reserve());
                    self.hidden_layer = Some(number);
                    return Some(reference(number));
                }
                if properties.contains_key("ActualText") {
                    return Some(self.copy(value, role, 0));
                }
                let number = self.shown_layer.unwrap_or_else(|| self.reserve());
                self.shown_layer = Some(number);
                Some(reference(number))
            },
            _ => Some(self.copy(value, role, 0)),
        }
    }

    /// Whether something in a layer, or a list of them, isn't seen.
    fn hides(&mut self, layer: &Object) -> bool {
        self.layers
            .layer(layer, None, Some(self.document), &self.hidden)
            .is_hidden
    }

    /// What's used of `lists` by a content that has `names`, and by `drawings`,
    /// if all of them can be read.
    fn used(
        &mut self,
        lists: &[(&'static str, Role, Arc<Object>)],
        names: &HashSet<String>,
        drawings: Vec<Object>,
    ) -> Option<HashSet<Named>> {
        let listed = |(kind, name): &Named| {
            let (.., list) = lists.iter().find(|(list, ..)| list == kind)?;
            Some((*kind, list.as_dict()?.get(name)?.clone()))
        };
        let mut to_see = drawings;
        let mut used = HashSet::new();
        let mut names: Vec<Named> = in_any_list(names).collect();
        let mut seen = HashSet::new();
        loop {
            for name in names.drain(..) {
                if let Some((kind, value)) = listed(&name) {
                    to_see.extend(self.drawing_in(kind, &value));
                    used.insert(name);
                }
            }
            let Some(drawing) = to_see.pop() else { break };
            budget::spend(DRAWING_BUDGET_UNITS);
            let borrowed: Option<Rc<Borrowed>> = match drawing {
                Object::Reference(of) if !seen.insert(of) => continue,
                Object::Reference(of) => match self.borrowed.get(&of) {
                    Some(borrowed) => borrowed.clone(),
                    None => {
                        let borrowed = self.borrowed_by(&drawing).map(Rc::new);
                        self.borrowed.insert(of, borrowed.clone());
                        borrowed
                    },
                },
                drawing => self.borrowed_by(&drawing).map(Rc::new),
            };
            let borrowed = borrowed?;
            budget::spend(DRAWING_BUDGET_UNITS * borrowed.names.len());
            to_see.extend(borrowed.drawings.iter().cloned());
            names.extend(borrowed.names.difference(&used).cloned());
        }
        Some(used)
    }

    /// What a form, font, pattern or mask may take from what draws it, if it
    /// can be read.
    fn borrowed_by(&mut self, drawing: &Object) -> Option<Borrowed> {
        let mut borrowed = Borrowed::default();
        let (names, resources) = self.drawn_with(drawing);
        let resources = resources.and_then(|resources| self.shared(&resources));
        let own: HashMap<&str, Arc<Object>> = LISTS
            .into_iter()
            .filter_map(|(kind, _)| {
                let list = resources.as_ref()?.as_dict()?.get(kind)?;
                Some((kind, self.shared(list)?))
            })
            .collect();
        for (kind, name) in in_any_list(&names?) {
            let list = own.get(kind).and_then(|list| list.as_dict());
            match list.and_then(|list| list.get(&name)) {
                Some(value) => borrowed.drawings.extend(self.drawing_in(kind, value)),
                None => {
                    borrowed.names.insert((kind, name));
                },
            }
        }
        Some(borrowed)
    }

    /// The names that a form, pattern or font draws with, if all of it can be
    /// read, and its resources.
    fn drawn_with(&mut self, drawing: &Object) -> (Option<HashSet<String>>, Option<Object>) {
        let nothing = (Some(HashSet::new()), None);
        let of = drawing.as_reference();
        let Some(drawing) = self.shared(drawing) else {
            return nothing;
        };
        let Some(dict) = drawing.as_dict() else {
            return nothing;
        };
        let subtype = self.document.entry_name(dict, "Subtype");
        let resources = dict.get("Resources").cloned();
        match (&*drawing, subtype.as_deref(), of) {
            (Object::Stream { .. }, None | Some("Form"), Some(of)) => {
                (self.names_of(of).as_deref().cloned(), resources)
            },
            (Object::Dictionary(_), Some("Type3"), _) => {
                let glyphs = self.resolved(dict.get("CharProcs"));
                let glyphs = glyphs.iter().filter_map(Object::as_dict);
                (self.names_of_all(glyphs.flat_map(|glyphs| glyphs.values())), resources)
            },
            _ => nothing,
        }
    }

    /// The names in a page's content, if all of it can be read.
    fn names_of_page(&mut self, index: usize, page: &Dictionary) -> Option<HashSet<String>> {
        let content = self.document.cached_page_content(index).ok()?;
        let mut names = names_in(&content);
        // It's without the parts that can't be read
        if let Some(Object::Array(parts)) = self.resolved(page.get("Contents")) {
            names.extend(self.names_of_all(parts.iter())?);
        }
        Some(names)
    }

    fn names_of_all<'a>(
        &mut self,
        streams: impl Iterator<Item = &'a Object>,
    ) -> Option<HashSet<String>> {
        let mut names = HashSet::new();
        for of in streams.filter_map(Object::as_reference) {
            names.extend(self.names_of(of)?.iter().cloned());
        }
        Some(names)
    }

    /// The names in a form's content, or a glyph's, if it can be read. One that
    /// isn't there has none.
    fn names_of(&mut self, of: ObjectRef) -> Option<Rc<HashSet<String>>> {
        if let Some(names) = self.names.get(&of) {
            return names.clone();
        }
        let names = match self.document.load_object(of) {
            Ok(stream @ Object::Stream { .. }) => {
                let content = self.document.decode_stream_with_encryption(&stream, of);
                content.ok().map(|content| names_in(&content))
            },
            _ => Some(HashSet::new()),
        };
        let names = names.map(Rc::new);
        self.names.insert(of, names.clone());
        names
    }

    /// What can draw with resources in something that a list has.
    fn drawing_in(&self, list: &str, value: &Object) -> Vec<Object> {
        match list {
            "Font" | "Pattern" | "XObject" => vec![value.clone()],
            "ExtGState" => {
                let Some(state) = self.shared(value) else {
                    return Vec::new();
                };
                let entry = |key: &str| self.shared(state.as_dict()?.get(key)?);
                let mask = entry("SMask").and_then(|mask| mask.as_dict()?.get("G").cloned());
                let font = entry("Font").and_then(|font| font.as_array()?.first().cloned());
                mask.into_iter().chain(font).collect()
            },
            _ => Vec::new(),
        }
    }

    fn annotation(&mut self, note: &Dictionary) -> Object {
        let mut kept = self.only(note, Role::Annotation.entries());
        kept.insert("Type".into(), name("Annot"));
        let kind = self.document.entry_name(note, "Subtype");
        let kind = kind.unwrap_or_default();
        if let Some(look) = self.look(note) {
            kept.insert("AP".into(), dictionary([("N", look)]));
        } else if note.contains_key("AP") {
            // It says that a drawing is all it shows, though it's lost
            kept.insert("AP".into(), Object::Dictionary(Dictionary::new()));
        } else if kind == "Stamp" {
            // Which of the usual ones it is
            kept.extend(self.only(note, &[("Name", Role::Plain)]));
        }
        if notes::is_written(self.document, note, &kind) {
            let texts = ["Contents", "DA", "DS", "Cap", "CP", "CO"];
            kept.extend(self.only(note, &texts.map(|key| (key, Role::Plain))));
        }
        if !kind.eq_ignore_ascii_case("Widget") {
            return Object::Dictionary(kept);
        }

        // A form lists its fields, so each is an object of its own
        let number = self.reserve();
        kept.extend(self.field(note, number));
        self.fields.push(number);
        self.unwritten_fields
            .push((number, Object::Dictionary(kept)));
        reference(number)
    }

    /// What an annotation looks like: its drawing, or only the one for its state
    /// if it has some for others.
    fn look(&mut self, note: &Dictionary) -> Option<Object> {
        let looks = self.resolved(note.get("AP"))?;
        let look = looks.as_dict()?.get("N")?;
        match self.resolved(Some(look))? {
            Object::Stream { .. } => Some(self.copy(look, Role::Drawing, 0)),
            Object::Dictionary(states) => {
                let state = self.document.entry_name(note, "AS");
                let is_kept = |name: &str| state.as_deref().is_none_or(|state| state == name);
                let mut kept = Dictionary::new();
                for (name, look) in in_order(&states).filter(|(name, _)| is_kept(name)) {
                    // One state can't have states of its own
                    if matches!(self.resolved(Some(look)), Some(Object::Stream { .. })) {
                        kept.insert(name.clone(), self.copy(look, Role::Drawing, 0));
                    }
                }
                // Readers show the only one that there is, if none is chosen
                let is_only = state.is_none() && kept.len() == 1 && states.len() > 1;
                (!kept.is_empty() && !is_only).then_some(Object::Dictionary(kept))
            },
            _ => None,
        }
    }

    /// What draws a field, and its value if it has no drawing or a reader makes
    /// its own.
    fn field(&mut self, widget: &Dictionary, number: usize) -> Dictionary {
        let found = self.inherited(widget, &FIELD_KEYS);
        let kind = found.get("FT").and_then(Object::as_name);
        let flags = found.get("Ff").and_then(Object::as_integer).unwrap_or(0) as u32;
        // A button's drawing is chosen by its state, or by its value
        let has_look = !self.makes_drawings
            && match kind {
                Some("Btn") if widget.contains_key("AS") => true,
                Some("Btn") if flags & field_flags::PUSH_BUTTON == 0 => false,
                _ => self.document.widget_draws_its_own_appearance(widget),
            };
        let mut kept = found.clone();
        // A signature says who signed
        if kind != Some("Sig") && !has_look {
            let mut value = self.inherited(widget, &VALUE_KEYS);
            let is_password = flags & field_flags::PASSWORD != 0 && kind == Some("Tx");
            if is_password && value.contains_key("V") {
                value.insert("V".into(), Object::String(b"********".to_vec()));
            }
            if flags & field_flags::COMBO != 0 && kind == Some("Ch") {
                only_chosen(&mut value);
            }
            kept.extend(value);
        }
        // The look of a button, such as its caption and colours
        if let (false, Some(look)) = (has_look, widget.get("MK")) {
            let look = self.copy(look, Role::Caption, 0);
            kept.insert("MK".into(), look);
        }
        // Fields with the same name are one, so none keeps its own
        kept.insert("T".into(), Object::String(format!("{number}").into_bytes()));
        kept
    }

    /// What a field has of `keys`, itself or from the nearest of its parents.
    fn inherited(&mut self, widget: &Dictionary, keys: &[&str]) -> Dictionary {
        let mut kept = Dictionary::new();
        // Many can have the same parent, with a long list of its children
        let mut parents: Vec<ObjectRef> = Vec::new();
        let mut parent: Option<Arc<Object>> = None;
        loop {
            let this = match &parent {
                None => widget,
                Some(parent) => match parent.as_dict() {
                    Some(parent) => parent,
                    None => break,
                },
            };
            for key in keys {
                if kept.contains_key(*key) {
                    continue;
                }
                if let Some(value) = this.get(*key).and_then(|value| self.shared(value)) {
                    if matches!(*value, Object::Dictionary(_) | Object::Stream { .. }) {
                        continue;
                    }
                    let value = self.copy(&value, Role::Plain, 0);
                    kept.insert(key.to_string(), value);
                }
            }
            let Some(of) = this.get("Parent").and_then(Object::as_reference) else {
                break;
            };
            if parents.contains(&of) || parents.len() == MAX_FIELD_PARENTS {
                break;
            }
            parents.push(of);
            parent = self.document.load_object_shared(of).ok();
            if parent.is_none() {
                break;
            }
        }
        kept
    }

    /// The form that the pages' fields are in, with the fonts they're drawn in.
    fn form(&mut self) -> Option<Object> {
        if self.fields.is_empty() {
            return None;
        }
        let fields = self
            .fields
            .iter()
            .map(|number| reference(*number))
            .collect();
        let mut form = Dictionary::from([("Fields".to_string(), Object::Array(fields))]);
        let catalog = self.document.catalog().ok()?;
        if let Some(whole) = self.resolved(catalog.as_dict()?.get("AcroForm")) {
            let whole = whole.as_dict()?;
            let keys = ["DA", "Q", "NeedAppearances"];
            form.extend(self.only(whole, &keys.map(|key| (key, Role::Plain))));
            if let Some(Object::Dictionary(resources)) = self.resolved(whole.get("DR")) {
                let fonts = self.only(&resources, &[("Font", Role::Fonts)]);
                form.insert("DR".into(), Object::Dictionary(fonts));
            }
        }
        Some(Object::Dictionary(form))
    }

    /// Writes the layers that are used, and which of them show.
    fn write_layers(&mut self) -> Result<Option<Object>> {
        for (number, label) in [(self.shown_layer, "Shown"), (self.hidden_layer, "Hidden")] {
            if let Some(number) = number {
                let label = Object::String(label.as_bytes().to_vec());
                self.object(number, &dictionary([("Type", name("OCG")), ("Name", label)]))?;
            }
        }
        let list = |layers: &[Option<usize>]| {
            Object::Array(layers.iter().flatten().map(|n| reference(*n)).collect())
        };
        let all = [self.shown_layer, self.hidden_layer];
        let layers = dictionary([
            ("OCGs", list(&all)),
            ("D", dictionary([("OFF", list(&[self.hidden_layer]))])),
        ]);
        Ok((all != [None, None]).then_some(layers))
    }

    fn only(&mut self, dict: &Dictionary, entries: &[(&str, Role)]) -> Dictionary {
        entries
            .iter()
            .filter_map(|(key, role)| Some((key.to_string(), self.copy(dict.get(*key)?, *role, 0))))
            .collect()
    }

    fn resolved(&self, object: Option<&Object>) -> Option<Object> {
        self.document.resolve_object(object?).ok()
    }

    /// `object`, or what it refers to, which isn't copied.
    fn shared(&self, object: &Object) -> Option<Arc<Object>> {
        match object {
            Object::Reference(of) => self.document.load_object_shared(*of).ok(),
            object => Some(Arc::new(object.clone())),
        }
    }

    /// `object` with what draws of it, by what it is, and its references to
    /// other objects as they're numbered here.
    fn copy(&mut self, object: &Object, role: Role, depth: usize) -> Object {
        if depth > MAX_DEPTH {
            return Object::Null;
        }
        match object {
            Object::Reference(of) => {
                if let Some(number) = self.numbers.get(&(*of, role)) {
                    return reference(*number);
                }
                let number = self.reserve();
                self.numbers.insert((*of, role), number);
                self.queue.push_back((*of, role, number));
                reference(number)
            },
            Object::Array(items) => {
                let family = items.first().filter(|_| role == Role::ColorSpace);
                let family = self.resolved(family);
                let family = family.as_ref().and_then(Object::as_name);
                // What describes some of the inks of a colour space comes last
                let most = if family.is_some() { 4 } else { usize::MAX };
                Object::Array(
                    items
                        .iter()
                        .take(most)
                        .enumerate()
                        .map(|(i, item)| self.copy(item, role.item(i, family), depth + 1))
                        .collect(),
                )
            },
            Object::Dictionary(dict) => self.dictionary(dict, role, depth),
            // A stream is always an object of its own
            Object::Stream { .. } => Object::Null,
            plain => plain.clone(),
        }
    }

    fn dictionary(&mut self, dict: &Dictionary, role: Role, depth: usize) -> Object {
        if role == Role::Plain {
            return Object::Null;
        }
        let mut kept = Dictionary::new();
        for (key, role) in role.entries() {
            if let Some(value) = dict.get(*key).filter(|_| *role != Role::Resources) {
                kept.insert(key.to_string(), self.copy(value, *role, depth + 1));
            }
        }
        if let Some(role) = role.of_any_name() {
            for (key, value) in in_order(dict) {
                kept.insert(key.clone(), self.copy(value, role, depth + 1));
            }
        }
        if let Some(kind) = role.name() {
            kept.insert("Type".into(), name(kind));
        }
        Object::Dictionary(kept)
    }

    fn write_queued(&mut self) -> Result<()> {
        while let Some((of, role, number)) = self.queue.pop_front() {
            let object = self.document.load_object_shared(of);
            let copied = match object.as_deref() {
                Ok(Object::Stream { .. }) if !role.can_be_a_stream() => Object::Null,
                Ok(Object::Stream { dict, data }) => {
                    // Without it, a page would lose a drawing and not say so
                    let (dict, data) = self.document.decrypted_stream(dict, data, of)?;
                    self.stream(&dict, data, role)?
                },
                Ok(object) => self.copy(object, role, 0),
                Err(_) => Object::Null,
            };
            let copied = self.with_resources(copied, of, role);
            self.object(number, &copied)?;
        }
        Ok(())
    }

    fn stream(&mut self, dict: &Dictionary, mut data: Vec<u8>, role: Role) -> Result<Object> {
        let Object::Dictionary(mut kept) = self.dictionary(dict, role, 0) else {
            return Ok(Object::Null);
        };
        let filters = [("Filter", Role::Plain), ("DecodeParms", Role::DecodeParms)];
        kept.extend(self.only(dict, &filters));
        if !kept.contains_key("Filter") && data.len() >= LEAST_COMPRESSED {
            data = compressed(&data)?;
            kept.insert("Filter".into(), name("FlateDecode"));
        }
        Ok(Object::Stream {
            dict: kept,
            data: data.into(),
        })
    }

    /// A form, pattern or font `of` the document with the resources that it
    /// draws with, as a page has.
    fn with_resources(&mut self, mut copied: Object, of: ObjectRef, role: Role) -> Object {
        if !matches!(role, Role::Drawing | Role::Pattern | Role::Font) {
            return copied;
        }
        let (Object::Stream { dict, .. } | Object::Dictionary(dict)) = &mut copied else {
            return copied;
        };
        let (names, resources) = self.drawn_with(&Object::Reference(of));
        if let Some(resources) = resources.and_then(|resources| self.shared(&resources)) {
            let resources = self.resources(&resources, names.as_ref(), Vec::new());
            dict.insert("Resources".into(), resources);
        }
        copied
    }

    fn object(&mut self, number: usize, object: &Object) -> Result<()> {
        let start = self.out.len();
        self.offsets[number - 1] = Some(start);
        writeln!(self.out, "{number} 0 obj")?;
        self.value(object)?;
        let data = match object {
            Object::Stream { data, .. } => data.len(),
            _ => 0,
        };
        budget::spend(BYTE_BUDGET_UNITS * (self.out.len() - start - data));
        self.out.extend_from_slice(b"\nendobj\n");
        Ok(())
    }

    fn value(&mut self, object: &Object) -> Result<()> {
        match object {
            Object::Null => self.out.extend_from_slice(b"null"),
            Object::Boolean(b) => write!(self.out, "{b}")?,
            Object::Integer(i) => write!(self.out, "{i}")?,
            // Never with an exponent, which PDF doesn't have
            Object::Real(r) if r.is_finite() => write!(self.out, "{r}")?,
            Object::Real(_) => self.out.push(b'0'),
            Object::String(bytes) => {
                self.out.push(b'<');
                for byte in bytes {
                    write!(self.out, "{byte:02X}")?;
                }
                self.out.push(b'>');
            },
            Object::Name(name) => self.name(name)?,
            Object::Array(items) => {
                self.out.push(b'[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push(b' ');
                    }
                    self.value(item)?;
                }
                self.out.push(b']');
            },
            Object::Dictionary(dict) => self.entries(dict)?,
            Object::Stream { dict, data } => {
                let mut dict = dict.clone();
                dict.insert("Length".into(), Object::Integer(data.len() as i64));
                self.entries(&dict)?;
                self.out.extend_from_slice(b"\nstream\n");
                self.out.extend_from_slice(data);
                self.out.extend_from_slice(b"\nendstream");
            },
            Object::Reference(of) => write!(self.out, "{} 0 R", of.id)?,
        }
        Ok(())
    }

    fn entries(&mut self, dict: &Dictionary) -> Result<()> {
        self.out.extend_from_slice(b"<<");
        for (key, value) in in_order(dict) {
            self.name(key)?;
            self.out.push(b' ');
            self.value(value)?;
        }
        self.out.extend_from_slice(b">>");
        Ok(())
    }

    fn name(&mut self, name: &str) -> Result<()> {
        self.out.push(b'/');
        for byte in crate::lexer::name_to_bytes(name) {
            if byte.is_ascii_graphic() && !b"#/%()<>[]{}".contains(&byte) {
                self.out.push(byte);
            } else {
                write!(self.out, "#{byte:02X}")?;
            }
        }
        Ok(())
    }

    fn finish(mut self, catalog: usize) -> Result<Vec<u8>> {
        let start = self.out.len();
        let size = self.offsets.len() + 1;
        write!(self.out, "xref\n0 {size}\n0000000000 65535 f \n")?;
        for offset in &self.offsets {
            let offset =
                offset.ok_or_else(|| Error::InvalidPdf("an object isn't written".into()))?;
            writeln!(self.out, "{offset:010} 00000 n ")?;
        }
        write!(
            self.out,
            "trailer\n<</Root {catalog} 0 R/Size {size}>>\nstartxref\n{start}\n%%EOF\n"
        )?;
        Ok(self.out)
    }
}

/// `dict`'s entries, always in the same order, so that the same pages always
/// give the same file.
fn in_order(dict: &Dictionary) -> impl Iterator<Item = (&String, &Object)> {
    dict.iter().collect::<BTreeMap<_, _>>().into_iter()
}

fn compressed(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// The names in a page's content, which are what it uses, and others that
/// look like one in its strings and images.
fn names_in(content: &[u8]) -> HashSet<String> {
    content
        .split(|byte| *byte == b'/')
        .skip(1)
        .map(|after| {
            let regular = |byte: &u8| !b" \t\r\n\x0C\0()<>[]{}%".contains(byte);
            let end = after
                .iter()
                .position(|byte| !regular(byte))
                .unwrap_or(after.len());
            crate::lexer::decode_name_bytes(&after[..end])
        })
        .collect()
}

/// Leaves in a field's value only the options that are chosen, as a list that
/// drops down shows no other. Each is what it says, or that after what it's
/// known by.
fn only_chosen(value: &mut Dictionary) {
    let chosen: Vec<Object> = match value.get("V") {
        Some(Object::Array(chosen)) => chosen.clone(),
        chosen => chosen.into_iter().cloned().collect(),
    };
    if let Some(Object::Array(options)) = value.get_mut("Opt") {
        options.retain(|option| match option {
            Object::Array(option) => option.iter().any(|name| chosen.contains(name)),
            option => chosen.contains(option),
        });
    }
    value.remove("TI");
    value.remove("I");
}

/// Whether a page has an annotation with a drawing of its own, such as a stamp.
pub(crate) fn shows_a_note(document: &PdfDocument, index: usize, page: &Dictionary) -> bool {
    let resolved = |object: &Object| document.resolve_object(object).ok();
    let Some(Object::Array(annotations)) = page.get("Annots").and_then(resolved) else {
        return false;
    };
    let mut notes = Notes::of(document, index);
    annotations.iter().filter_map(resolved).any(|note| {
        note.as_dict().is_some_and(|note| {
            notes.seen(note).is_some_and(|kind| kind != "Link")
                && notes::drawing(document, note).is_some_and(|of| {
                    let drawing = document.load_object_shared(of);
                    drawing.is_ok_and(|look| {
                        matches!(&*look, Object::Stream { data, .. } if !data.is_empty())
                            && crate::lost::content(document, &look, of).is_some()
                    })
                })
        })
    })
}

fn name(name: &str) -> Object {
    Object::Name(name.to_string())
}

fn reference(number: usize) -> Object {
    Object::Reference(ObjectRef::new(number as u32, 0))
}

fn dictionary<'k>(entries: impl IntoIterator<Item = (&'k str, Object)>) -> Object {
    Object::Dictionary(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}
