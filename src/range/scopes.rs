//! Writes what draws a page with the resources that it finds where it's drawn.
//!
//! What a form, pattern or font names is looked for in its own resources, and
//! then in those of what draws it, out to the page's, as when a page is read. So
//! the same form can draw something else elsewhere. Each is written with all
//! that it uses in resources of its own, once for each of the ways that its
//! names are found, and needs nothing of what draws it.

use super::roles::{Role, LISTS};
use super::{dictionary, name, reference, Dictionary, Writer, BYTE_BUDGET_UNITS};
use crate::object::{Object, ObjectRef};
use crate::{budget, Result};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// How deep what draws is in what draws it. Forms go as deep as a hundred, and
/// a mask is in a list of states, which can be objects too.
const MAX_OPEN: usize = 160;

/// How many times what's drawn on a page is written again as it's drawn in
/// another way. When a page is read, it's as many forms that are. Forms that draw
/// each other have more ways than could be written, and only a few files have
/// any.
const MAX_WAYS: usize = 500;

/// How many of the ways that something was drawn are looked at for one that's
/// the same, from the last.
const WAYS_LOOKED_AT: usize = 64;

/// What it takes to look at a drawing once more.
const DRAWING_BUDGET_UNITS: usize = 200;

/// What it takes to look for a name in the resources of one thing.
const NAME_BUDGET_UNITS: usize = 25;

/// What it takes to look for a name in what one of the things that depend on it
/// has kept.
const DEPENDENT_BUDGET_UNITS: usize = 100;

/// What it takes to keep a name for one of the things that depend on it, which
/// is more for what they all take in memory than for the time.
const TAKEN_BUDGET_UNITS: usize = 1000;

/// The names in some content.
pub(super) type Names = HashSet<Rc<str>>;

/// A name in one of [`LISTS`], by its place there: each can have its own.
type Named = (usize, Rc<str>);

/// The place of the list of colour spaces.
const COLOR_SPACES: usize = 0;
const _: () = assert!(matches!(LISTS[COLOR_SPACES].1, Role::ColorSpace));

/// Resources, with a dictionary for each of [`LISTS`] that they have.
struct Scope {
    /// Its own, and the same for the same resources, unless they're a page's.
    id: usize,
    lists: [Option<Arc<Object>>; LISTS.len()],
}

impl Scope {
    fn list(&self, list: usize) -> Option<&Dictionary> {
        self.lists[list].as_ref()?.as_dict()
    }

    fn names(&self) -> impl Iterator<Item = Named> + '_ {
        let lists = (0..LISTS.len()).filter_map(|list| Some((list, self.list(list)?)));
        lists.flat_map(|(list, names)| names.keys().map(move |name| (list, name.as_str().into())))
    }
}

/// What a name stands for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Nothing,
    Object(ObjectRef),
    /// Something written in the resources that have this `id`.
    In(usize),
}

/// Something that's being written, within the one before it.
struct Open {
    of: ObjectRef,
    role: Role,
    number: usize,
    /// Its resources, if it has any of its own.
    scope: Option<Rc<Scope>>,
    way: Way,
}

/// What decides how something is written, besides what it is.
#[derive(Default)]
struct Way {
    /// What it, and all that it draws, found outside it for each name that they
    /// looked for, in each of [`LISTS`].
    taken: HashMap<Rc<str>, [Option<Found>; LISTS.len()]>,
    /// Whether it has all that's outside it, as what it uses can't be read.
    takes_all: bool,
    /// All that it draws.
    drawn: HashSet<ObjectRef>,
    /// The numbers of what it's drawn in and draws again, which readers leave
    /// out only if it's the same object. 0 is for what can't be used again.
    within: HashSet<usize>,
}

impl Way {
    fn taken(&self) -> impl Iterator<Item = (Named, Found)> + '_ {
        self.taken.iter().flat_map(|(name, found)| {
            let found = found.iter().enumerate();
            found.filter_map(|(list, found)| Some(((list, Rc::clone(name)), (*found)?)))
        })
    }
}

struct Written {
    number: usize,
    way: Way,
    /// The `id` of each of the scopes outside it, from the nearest.
    outside: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Drawings {
    page: Option<Rc<Scope>>,
    open: Vec<Open>,
    written: HashMap<(ObjectRef, Role), Vec<Written>>,
    /// How many of them were written again for this page.
    again_here: usize,
    /// By the object that they are, or that has them.
    scopes: HashMap<ObjectRef, Rc<Scope>>,
    last_id: usize,
}

impl Role {
    /// Whether something may draw with the resources that it's in, or have what
    /// does.
    fn draws(self) -> bool {
        use Role::*;
        matches!(self, Drawing | Font | Fonts | Glyphs | Pattern | SizedFont | SoftMask | State)
    }
}

impl Writer<'_> {
    /// Starts to write a page that has `resources`, or something that's in none.
    pub(super) fn begin_page(&mut self, resources: Option<&Object>) {
        let page = resources.map(|resources| self.scope(resources, None));
        self.drawings.page = page;
        self.drawings.again_here = 0;
    }

    fn scope(&mut self, resources: &Object, owner: Option<ObjectRef>) -> Rc<Scope> {
        let key = resources.as_reference().or(owner);
        if let Some(scope) = key.and_then(|key| self.drawings.scopes.get(&key)) {
            return Rc::clone(scope);
        }
        let resources = self.shared(resources);
        let resources = resources.as_ref().and_then(|resources| resources.as_dict());
        self.drawings.last_id += 1;
        let scope = Rc::new(Scope {
            id: self.drawings.last_id,
            lists: LISTS.map(|(list, _)| {
                let list = self.shared(resources?.get(list)?)?;
                list.as_dict().is_some().then_some(list)
            }),
        });
        if let Some(key) = key {
            self.drawings.scopes.insert(key, Rc::clone(&scope));
        }
        scope
    }

    /// The scopes where a name is looked for, from the nearest, each with how
    /// many of what's open aren't within it.
    fn scopes(&self) -> impl Iterator<Item = (usize, &Rc<Scope>)> {
        let open = self.drawings.open.iter().enumerate().rev();
        let open = open.filter_map(|(i, open)| Some((i + 1, open.scope.as_ref()?)));
        open.chain(self.drawings.page.iter().map(|page| (0, page)))
    }

    /// What `name` stands for here, and how many of what's open aren't within
    /// the one that has it.
    fn find(&self, (list, name): &Named) -> (Found, Option<&Object>, usize) {
        for (outside, scope) in self.scopes() {
            let Some(names) = scope.list(*list) else {
                continue;
            };
            budget::spend(NAME_BUDGET_UNITS);
            let Some(object) = names.get(&**name) else {
                continue;
            };
            let is_there = match self.shared(object).as_deref() {
                Some(Object::Null) => false,
                // Readers go on to look for a font that they can use, which one
                // that's damaged isn't
                font if LISTS[*list].1 == Role::Font => {
                    font.is_some_and(|font| font.as_dict().is_some())
                },
                _ => true,
            };
            if is_there {
                let found = match object {
                    Object::Reference(of) => Found::Object(*of),
                    _ => Found::In(scope.id),
                };
                return (found, Some(object), outside);
            }
        }
        (Found::Nothing, None, 0)
    }

    /// What `name` stands for here, on which all that's open within the one that
    /// has it then depends.
    fn take(&mut self, name: Named) -> Option<Object> {
        let (found, object, outside) = self.find(&name);
        let object = object.cloned();
        let dependent = self.drawings.open.len() - outside;
        budget::spend(DEPENDENT_BUDGET_UNITS * dependent);
        for open in &mut self.drawings.open[outside..] {
            let taken = open.way.taken.entry(Rc::clone(&name.1));
            let taken = taken.or_insert_with(|| {
                budget::spend(TAKEN_BUDGET_UNITS);
                Default::default()
            });
            taken[name.0] = Some(found);
        }
        object
    }

    /// What's used here by a content that has `names`, or all that it could use
    /// if it can't be read, as when it's too long.
    pub(super) fn resources(&mut self, names: Option<&Names>) -> Dictionary {
        let mut named: Vec<Named> = Vec::new();
        if let Some(names) = names {
            for list in 0..LISTS.len() {
                named.extend(names.iter().map(|name| (list, Rc::clone(name))));
            }
            // Used in place of the plain ones, without being named
            let nearest = self.scopes().next().map(|(_, scope)| scope);
            if let Some(colors) = nearest.and_then(|nearest| nearest.list(COLOR_SPACES)) {
                budget::spend(colors.len());
                let defaults = colors.keys().filter(|name| name.starts_with("Default"));
                named.extend(defaults.map(|name| (COLOR_SPACES, name.as_str().into())));
            }
        } else {
            named.extend(self.scopes().flat_map(|(_, scope)| scope.names()));
            for open in &mut self.drawings.open {
                open.way.takes_all = true;
            }
        }
        // Always in the same order, as the same pages always give the same file
        named.sort_unstable();
        named.dedup();

        let mut kept = Dictionary::new();
        for (list, name) in named {
            let Some(object) = self.take((list, Rc::clone(&name))) else {
                continue;
            };
            let (kind, role) = LISTS[list];
            let is_seen = role != Role::Drawing || self.is_seen(&object);
            let object = if is_seen {
                self.resource(role, &object)
            } else if self.is_in_many(list, &name) {
                // Without it, the name would be looked for further out
                reference(self.nothing())
            } else {
                continue;
            };
            let list = kept
                .entry(kind.to_string())
                .or_insert_with(|| Object::Dictionary(Dictionary::new()));
            if let Object::Dictionary(list) = list {
                list.insert(name.to_string(), object);
            }
        }
        kept
    }

    /// Whether more than one of the scopes here have `name`.
    fn is_in_many(&self, list: usize, name: &str) -> bool {
        let scopes = self.scopes().filter_map(|(_, scope)| scope.list(list));
        scopes.filter(|list| list.contains_key(name)).count() > 1
    }

    /// Whether something is an image or form that isn't in a hidden layer.
    fn is_seen(&mut self, drawing: &Object) -> bool {
        match self.shared(drawing).as_deref() {
            Some(Object::Stream { dict, .. }) => {
                !dict.get("OC").is_some_and(|layer| self.hides(layer))
            },
            _ => false,
        }
    }

    /// Something in a list of resources.
    fn resource(&mut self, role: Role, value: &Object) -> Object {
        match role {
            Role::Properties if self.hides(value) => {
                let number = self.hidden_layer.unwrap_or_else(|| self.reserve());
                self.hidden_layer = Some(number);
                reference(number)
            },
            Role::Properties => {
                let properties = self.shared(value);
                let properties = properties.as_ref().and_then(|value| value.as_dict());
                if properties.is_some_and(|has| has.contains_key("ActualText")) {
                    return self.copy(value, role, 0);
                }
                let number = self.shown_layer.unwrap_or_else(|| self.reserve());
                self.shown_layer = Some(number);
                reference(number)
            },
            _ => self.copy(value, role, 0),
        }
    }

    /// The number of what's `of` the document as it's drawn here, if it's
    /// something that draws. It's written if it isn't yet.
    pub(super) fn drawing(&mut self, of: ObjectRef, role: Role) -> Option<usize> {
        if !role.draws() {
            return None;
        }
        budget::spend(DRAWING_BUDGET_UNITS);
        let open = &mut self.drawings.open;
        if let Some(i) = open.iter().position(|o| (o.of, o.role) == (of, role)) {
            let number = open[i].number;
            for inside in &mut open[i + 1..] {
                inside.way.within.insert(number);
            }
            return Some(number);
        }
        if let Some(number) = self.written(of, role) {
            return Some(number);
        }
        if self.drawings.open.len() >= MAX_OPEN {
            for open in &mut self.drawings.open {
                open.way.within.insert(0);
            }
            return Some(self.nothing());
        }
        let is_again = self.drawings.written.contains_key(&(of, role));
        self.drawings.again_here += usize::from(is_again);
        let number = self.reserve();
        if let Err(e) = self.write_drawing(of, role, number) {
            self.failure.get_or_insert(e);
        }
        Some(number)
    }

    /// The number of one that's already written and is the same here.
    fn written(&mut self, of: ObjectRef, role: Role) -> Option<usize> {
        let written = self.drawings.written.get(&(of, role))?;
        let is_open = |number: &usize| self.drawings.open.iter().any(|o| o.number == *number);
        let is_same = |written: &&Written| {
            let way = &written.way;
            budget::spend(DRAWING_BUDGET_UNITS);
            let outside = || self.scopes().map(|(_, scope)| scope.id);
            way.within.iter().all(is_open)
                && !self.drawings.open.iter().any(|o| way.drawn.contains(&o.of))
                && (!way.takes_all || outside().eq(written.outside.iter().copied()))
                && way.taken().all(|(name, found)| self.find(&name).0 == found)
        };
        let mut latest = written.iter().rev().take(WAYS_LOOKED_AT);
        let same = latest.find(is_same);
        let has_many = self.drawings.again_here >= MAX_WAYS;
        let same = same.or_else(|| written.last().filter(|_| has_many))?;

        // What it's drawn in depends on all that it does
        let number = same.number;
        let takes_all = same.way.takes_all;
        let within = same.way.within.clone();
        let taken: Vec<Named> = same.way.taken().map(|(name, _)| name).collect();
        budget::spend(NAME_BUDGET_UNITS * same.way.drawn.len());
        if let Some(open) = self.drawings.open.last_mut() {
            open.way.drawn.extend(&same.way.drawn);
            open.way.drawn.insert(of);
        }
        for open in &mut self.drawings.open {
            open.way.takes_all |= takes_all;
            open.way.within.extend(&within);
        }
        for name in taken {
            self.take(name);
        }
        Some(number)
    }

    fn write_drawing(&mut self, of: ObjectRef, role: Role, number: usize) -> Result<()> {
        let object = self.document.load_object_shared(of);
        let object = object.as_deref().unwrap_or(&Object::Null);
        let outside = self.scopes().map(|(_, scope)| scope.id).collect();
        let (names, own) = self.drawn_with(of, object, role);
        let scope = own.map(|own| self.scope(&own, Some(of)));
        let has_own = scope.is_some();
        self.drawings.open.push(Open {
            of,
            role,
            number,
            scope,
            way: Way::default(),
        });

        let resources = self.resources(names.as_deref());
        let mut copied = match object {
            Object::Stream { .. } if !role.can_be_a_stream() => Object::Null,
            Object::Stream { dict, data } => self.stream(dict, data, of, role)?,
            object => self.copy(object, role, 0),
        };
        if let Object::Stream { dict, .. } | Object::Dictionary(dict) = &mut copied {
            if has_own || !resources.is_empty() {
                dict.insert("Resources".into(), Object::Dictionary(resources));
            }
        }

        let mut way = match self.drawings.open.pop() {
            Some(open) => open.way,
            None => unreachable!("it was opened above"),
        };
        way.within.remove(&number);
        budget::spend(NAME_BUDGET_UNITS * way.drawn.len());
        if let Some(user) = self.drawings.open.last_mut() {
            user.way.drawn.extend(&way.drawn);
            user.way.drawn.insert(of);
        }
        let written = self.drawings.written.entry((of, role)).or_default();
        if let (false, Object::Stream { data, .. }) = (written.is_empty(), &copied) {
            // A small file could have it written very many times
            budget::spend(BYTE_BUDGET_UNITS * data.len());
        }
        written.push(Written {
            number,
            way,
            outside,
        });
        self.object(number, &copied)
    }

    /// The names that a form, pattern or font draws with, if all of it can be
    /// read, and its resources.
    fn drawn_with(
        &mut self,
        of: ObjectRef,
        drawing: &Object,
        role: Role,
    ) -> (Option<Rc<Names>>, Option<Object>) {
        let nothing = (Some(Rc::default()), None);
        let Some(dict) = drawing.as_dict() else {
            return nothing;
        };
        if !matches!(role, Role::Drawing | Role::Pattern | Role::Font) {
            return nothing;
        }
        let resources = dict.get("Resources").filter(|resources| {
            let resources = self.shared(resources);
            resources.is_some_and(|resources| resources.as_dict().is_some())
        });
        let subtype = self.document.entry_name(dict, "Subtype");
        match (drawing, subtype.as_deref()) {
            (Object::Stream { .. }, None | Some("Form")) => (self.names_of(of), resources.cloned()),
            (Object::Dictionary(_), Some("Type3")) => {
                let glyphs = self.resolved(dict.get("CharProcs"));
                let glyphs = glyphs.iter().filter_map(Object::as_dict);
                let names = self.names_of_all(glyphs.flat_map(|glyphs| glyphs.values()));
                (names.map(Rc::new), resources.cloned())
            },
            _ => nothing,
        }
    }

    /// The number of a form that draws nothing.
    fn nothing(&mut self) -> usize {
        if let Some(number) = self.nothing {
            return number;
        }
        let number = self.reserve();
        self.nothing = Some(number);
        let corners = Object::Array(vec![Object::Integer(0); 4]);
        let form = dictionary([("Subtype", name("Form")), ("BBox", corners)]);
        if let Object::Dictionary(dict) = form {
            let data = Vec::new().into();
            if let Err(e) = self.object(number, &Object::Stream { dict, data }) {
                self.failure.get_or_insert(e);
            }
        }
        number
    }
}
