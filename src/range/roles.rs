//! What each object that draws a page can have (ISO 32000-1, by the tables
//! named here). An object is what it's reached as: a page's image is one
//! whatever it says that it is, as readers draw it all the same.

/// What an object is to the one that has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Role {
    /// Numbers, names, texts and lists of them.
    Plain,
    /// A stream of nothing but its data, or a name or text in its place.
    Data,
    Content,
    Resources,
    /// An image or a form.
    Drawing,
    Group,
    Font,
    Fonts,
    /// A font and its size.
    SizedFont,
    FontDescriptor,
    FontProgram,
    Encoding,
    CharacterSet,
    Glyphs,
    State,
    SoftMask,
    Pattern,
    Shading,
    Function,
    ColorSpace,
    Calibration,
    Profile,
    Annotation,
    Style,
    Caption,
    DecodeParms,
    /// What marked content says in place of what it draws.
    Properties,
}

/// The lists in a page's resources (Table 33), and what each is of. A name in
/// one of them is something else in another.
pub(super) const LISTS: [(&str, Role); 7] = [
    ("ColorSpace", Role::ColorSpace),
    ("ExtGState", Role::State),
    ("Font", Role::Font),
    ("Pattern", Role::Pattern),
    ("Properties", Role::Properties),
    ("Shading", Role::Shading),
    ("XObject", Role::Drawing),
];

impl Role {
    /// What a dictionary, or a stream's, has that draws.
    pub(super) fn entries(self) -> &'static [(&'static str, Role)] {
        use Role::*;
        match self {
            // Table 5, for every stream
            ColorSpace | Content | Data | Fonts | Glyphs | Plain | Resources | SizedFont => &[],
            // Tables 89, 95 and 144, and the short names of an inline image's
            Drawing => &[
                ("BBox", Plain),
                ("BPC", Plain),
                ("BitsPerComponent", Plain),
                ("CS", ColorSpace),
                ("ColorSpace", ColorSpace),
                ("D", Plain),
                ("Decode", Plain),
                ("FormType", Plain),
                ("Group", Group),
                ("H", Plain),
                ("Height", Plain),
                ("I", Plain),
                ("IM", Plain),
                ("ImageMask", Plain),
                ("Intent", Plain),
                ("Interpolate", Plain),
                ("Mask", Drawing),
                ("Matrix", Plain),
                ("Matte", Plain),
                ("Resources", Resources),
                ("SMask", Drawing),
                ("SMaskInData", Plain),
                ("Subtype", Plain),
                ("W", Plain),
                ("Width", Plain),
            ],
            // Table 147
            Group => &[("CS", ColorSpace), ("I", Plain), ("K", Plain), ("S", Plain)],
            // Tables 111, 112, 117 and 121
            Font => &[
                ("BaseFont", Plain),
                ("CIDSystemInfo", Calibration),
                ("CIDToGIDMap", Data),
                ("CharProcs", Glyphs),
                ("DW", Plain),
                ("DW2", Plain),
                ("DescendantFonts", Font),
                ("Encoding", Encoding),
                ("FirstChar", Plain),
                ("FontBBox", Plain),
                ("FontDescriptor", FontDescriptor),
                ("FontMatrix", Plain),
                ("LastChar", Plain),
                ("Name", Plain),
                ("Resources", Resources),
                ("Subtype", Plain),
                ("ToUnicode", CharacterSet),
                ("W", Plain),
                ("W2", Plain),
                ("Widths", Plain),
            ],
            // Table 122
            FontDescriptor => &[
                ("Ascent", Plain),
                ("AvgWidth", Plain),
                ("CapHeight", Plain),
                ("CharSet", Plain),
                ("Descent", Plain),
                ("Flags", Plain),
                ("FontBBox", Plain),
                ("FontFamily", Plain),
                ("FontFile", FontProgram),
                ("FontFile2", FontProgram),
                ("FontFile3", FontProgram),
                ("FontName", Plain),
                ("FontStretch", Plain),
                ("FontWeight", Plain),
                ("ItalicAngle", Plain),
                ("Leading", Plain),
                ("MaxWidth", Plain),
                ("MissingWidth", Plain),
                ("StemH", Plain),
                ("StemV", Plain),
                ("XHeight", Plain),
            ],
            // Table 127
            FontProgram => &[
                ("Length1", Plain),
                ("Length2", Plain),
                ("Length3", Plain),
                ("Subtype", Plain),
            ],
            // Tables 114 and 120, as a font's encoding is one or the other
            Encoding | CharacterSet => &[
                ("BaseEncoding", Plain),
                ("CIDSystemInfo", Calibration),
                ("CMapName", Plain),
                ("Differences", Plain),
                ("UseCMap", CharacterSet),
                ("WMode", Plain),
            ],
            // Table 58, without what's for a printer's inks and dots
            State => &[
                ("AIS", Plain),
                ("BM", Plain),
                ("CA", Plain),
                ("D", Plain),
                ("Font", SizedFont),
                ("LC", Plain),
                ("LJ", Plain),
                ("LW", Plain),
                ("ML", Plain),
                ("OP", Plain),
                ("OPM", Plain),
                ("RI", Plain),
                ("SA", Plain),
                ("SMask", SoftMask),
                ("TK", Plain),
                ("TR", Function),
                ("TR2", Function),
                ("ca", Plain),
                ("op", Plain),
            ],
            // Table 144
            SoftMask => &[
                ("BC", Plain),
                ("G", Drawing),
                ("S", Plain),
                ("TR", Function),
            ],
            // Tables 75 and 76
            Pattern => &[
                ("BBox", Plain),
                ("ExtGState", State),
                ("Matrix", Plain),
                ("PaintType", Plain),
                ("PatternType", Plain),
                ("Resources", Resources),
                ("Shading", Shading),
                ("TilingType", Plain),
                ("XStep", Plain),
                ("YStep", Plain),
            ],
            // Tables 78 to 84
            Shading => &[
                ("AntiAlias", Plain),
                ("BBox", Plain),
                ("Background", Plain),
                ("BitsPerComponent", Plain),
                ("BitsPerCoordinate", Plain),
                ("BitsPerFlag", Plain),
                ("ColorSpace", ColorSpace),
                ("Coords", Plain),
                ("Decode", Plain),
                ("Domain", Plain),
                ("Extend", Plain),
                ("Function", Function),
                ("Matrix", Plain),
                ("ShadingType", Plain),
                ("VerticesPerRow", Plain),
            ],
            // Tables 38 to 41
            Function => &[
                ("BitsPerSample", Plain),
                ("Bounds", Plain),
                ("C0", Plain),
                ("C1", Plain),
                ("Decode", Plain),
                ("Domain", Plain),
                ("Encode", Plain),
                ("FunctionType", Plain),
                ("Functions", Function),
                ("N", Plain),
                ("Order", Plain),
                ("Range", Plain),
                ("Size", Plain),
            ],
            // Tables 63 to 65, and Table 116 of a font's characters
            Calibration => &[
                ("BlackPoint", Plain),
                ("Gamma", Plain),
                ("Matrix", Plain),
                ("Ordering", Plain),
                ("Range", Plain),
                ("Registry", Plain),
                ("Supplement", Plain),
                ("WhitePoint", Plain),
            ],
            // Table 66
            Profile => &[("Alternate", ColorSpace), ("N", Plain), ("Range", Plain)],
            // Tables 164 to 182, but for what says something (see `annotation`).
            // A drawing doesn't replace the rest, as readers make their own for
            // a highlight, say.
            Annotation => &[
                ("AS", Plain),
                ("BE", Style),
                ("BS", Style),
                ("Border", Plain),
                ("C", Plain),
                ("CA", Plain),
                ("CL", Plain),
                ("F", Plain),
                ("IC", Plain),
                ("InkList", Plain),
                ("L", Plain),
                ("LE", Plain),
                ("LL", Plain),
                ("LLE", Plain),
                ("LLO", Plain),
                ("Q", Plain),
                ("QuadPoints", Plain),
                ("RD", Plain),
                ("Rect", Plain),
                ("Rotate", Plain),
                ("Subtype", Plain),
                ("Vertices", Plain),
            ],
            // Tables 166 and 167
            Style => &[("D", Plain), ("I", Plain), ("S", Plain), ("W", Plain)],
            // Table 189
            Caption => &[("BC", Plain), ("BG", Plain), ("CA", Plain), ("R", Plain)],
            // Tables 8, 11 and 12
            DecodeParms => &[
                ("BitsPerComponent", Plain),
                ("BlackIs1", Plain),
                ("ColorTransform", Plain),
                ("Colors", Plain),
                ("Columns", Plain),
                ("DamagedRowsBeforeError", Plain),
                ("EarlyChange", Plain),
                ("EncodedByteAlign", Plain),
                ("EndOfBlock", Plain),
                ("EndOfLine", Plain),
                ("JBIG2Globals", Data),
                ("K", Plain),
                ("Predictor", Plain),
                ("Rows", Plain),
            ],
            Properties => &[("ActualText", Plain)],
        }
    }

    /// What a dictionary has that can have any names for what's in it.
    pub(super) fn of_any_name(self) -> Option<Role> {
        match self {
            Role::Glyphs => Some(Role::Drawing),
            Role::Fonts => Some(Role::Font),
            _ => None,
        }
    }

    pub(super) fn can_be_a_stream(self) -> bool {
        use Role::*;
        matches!(
            self,
            CharacterSet
                | Content
                | Data
                | Drawing
                | Encoding
                | FontProgram
                | Function
                | Pattern
                | Profile
                | Shading
        )
    }

    /// The type that an object says it is, for the readers that ask.
    pub(super) fn name(self) -> Option<&'static str> {
        match self {
            Role::Annotation => Some("Annot"),
            Role::Font => Some("Font"),
            Role::FontDescriptor => Some("FontDescriptor"),
            Role::Pattern => Some("Pattern"),
            _ => None,
        }
    }

    /// What each item of an array is, by its place.
    pub(super) fn item(self, place: usize, family: Option<&str>) -> Role {
        match (self, family, place) {
            // Tables 62 to 72
            (Role::ColorSpace, Some("ICCBased"), 1) => Role::Profile,
            (Role::ColorSpace, Some("Indexed" | "I" | "Pattern"), 1) => Role::ColorSpace,
            (Role::ColorSpace, Some("Indexed" | "I"), 3) => Role::Data,
            (Role::ColorSpace, Some("Separation" | "DeviceN"), 2) => Role::ColorSpace,
            (Role::ColorSpace, Some("Separation" | "DeviceN"), 3) => Role::Function,
            (Role::ColorSpace, Some("CalGray" | "CalRGB" | "Lab"), 1) => Role::Calibration,
            (Role::ColorSpace, _, _) => Role::Plain,
            (Role::SizedFont, _, 0) => Role::Font,
            (Role::SizedFont, _, _) => Role::Plain,
            _ => self,
        }
    }
}
