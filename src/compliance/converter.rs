//! PDF/A conversion functionality.
//!
//! This module provides the ability to convert PDF documents to PDF/A compliance.
//!
//! ## Overview
//!
//! PDF/A conversion involves:
//! - Validating current compliance state
//! - Embedding all fonts
//! - Adding required XMP metadata
//! - Setting output intent with ICC profile
//! - Removing prohibited features (JavaScript, encryption, etc.)
//! - Flattening transparency (for PDF/A-1)
//!
//! ## Example
//!
//! ```ignore
//! use pdf_oxide::api::Pdf;
//! use pdf_oxide::compliance::{PdfAConverter, PdfALevel};
//!
//! let mut pdf = Pdf::open("document.pdf")?;
//! let converter = PdfAConverter::new(PdfALevel::A2b);
//! let result = converter.convert(&mut pdf)?;
//!
//! if result.success {
//!     pdf.save("document_pdfa.pdf")?;
//! }
//! ```
//!
//! ## Standards Reference
//!
//! - ISO 19005-1:2005 (PDF/A-1)
//! - ISO 19005-2:2011 (PDF/A-2)
//! - ISO 19005-3:2012 (PDF/A-3)

use super::types::{ComplianceError, ErrorCode, PdfALevel, ValidationResult};
use super::PdfAValidator;
use crate::actions::{self, OwnerSite, Trigger};
use crate::document::PdfDocument;
use crate::editor::DocumentEditor;
use crate::error::Result;
use crate::object::{Object, ObjectRef};

/// Configuration options for PDF/A conversion.
#[derive(Debug, Clone)]
pub struct ConversionConfig {
    /// Whether to embed fonts that are not embedded.
    pub embed_fonts: bool,
    /// Whether to remove JavaScript.
    pub remove_javascript: bool,
    /// Whether to remove encryption.
    pub remove_encryption: bool,
    /// Whether to flatten transparency (for PDF/A-1).
    pub flatten_transparency: bool,
    /// Whether to remove embedded files (for PDF/A-1/2).
    pub remove_embedded_files: bool,
    /// Has no effect: a structure tree cannot be added without tagging the
    /// content, which conversion cannot do, so an untagged document is
    /// reported as unfixable for the level A conformance levels.
    pub add_structure: bool,
    /// sRGB ICC profile data (optional, built-in default used if None).
    pub icc_profile: Option<Vec<u8>>,
}

impl Default for ConversionConfig {
    fn default() -> Self {
        Self {
            embed_fonts: true,
            remove_javascript: true,
            remove_encryption: true,
            flatten_transparency: true,
            remove_embedded_files: true,
            add_structure: false,
            icc_profile: None,
        }
    }
}

impl ConversionConfig {
    /// Create a new default configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set whether to embed fonts.
    pub fn embed_fonts(mut self, embed: bool) -> Self {
        self.embed_fonts = embed;
        self
    }

    /// Set whether to remove JavaScript.
    pub fn remove_javascript(mut self, remove: bool) -> Self {
        self.remove_javascript = remove;
        self
    }

    /// Set whether to flatten transparency.
    pub fn flatten_transparency(mut self, flatten: bool) -> Self {
        self.flatten_transparency = flatten;
        self
    }

    /// Has no effect; see [`ConversionConfig::add_structure`](Self#structfield.add_structure).
    #[deprecated(
        since = "0.3.80",
        note = "tagging cannot be added by conversion; an untagged document is reported as \
                unfixable for level A"
    )]
    pub fn add_structure(mut self, add: bool) -> Self {
        self.add_structure = add;
        self
    }

    /// Set custom ICC profile data.
    pub fn with_icc_profile(mut self, profile: Vec<u8>) -> Self {
        self.icc_profile = Some(profile);
        self
    }
}

/// Result of PDF/A conversion.
#[derive(Debug, Clone)]
pub struct ConversionResult {
    /// Whether conversion was successful: the converted document fails no
    /// rule the validator checks. Whether every rule was checked is
    /// `validation.status` (`Incomplete` while some are not).
    pub success: bool,
    /// Target PDF/A level.
    pub level: PdfALevel,
    /// Validation result after conversion.
    pub validation: ValidationResult,
    /// Actions taken during conversion.
    pub actions: Vec<ConversionAction>,
    /// Errors that prevented conversion.
    pub errors: Vec<ConversionError>,
}

impl ConversionResult {
    /// Create a new conversion result.
    fn new(level: PdfALevel) -> Self {
        Self {
            success: false,
            level,
            validation: ValidationResult::new(level),
            actions: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add an action to the result.
    fn add_action(&mut self, action: ConversionAction) {
        self.actions.push(action);
    }

    /// Add an error to the result.
    fn add_error(&mut self, error: ConversionError) {
        self.errors.push(error);
    }
}

/// Action taken during conversion.
#[derive(Debug, Clone)]
pub struct ConversionAction {
    /// Type of action.
    pub action_type: ActionType,
    /// Description of what was done.
    pub description: String,
    /// Related error code that was fixed (if any).
    pub fixed_error: Option<ErrorCode>,
}

impl ConversionAction {
    /// Create a new conversion action.
    fn new(action_type: ActionType, description: impl Into<String>) -> Self {
        Self {
            action_type,
            description: description.into(),
            fixed_error: None,
        }
    }

    /// Set the fixed error code.
    fn with_fixed_error(mut self, code: ErrorCode) -> Self {
        self.fixed_error = Some(code);
        self
    }
}

/// Types of conversion actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionType {
    /// Added XMP metadata.
    AddedXmpMetadata,
    /// Added PDF/A identification to XMP.
    AddedPdfaIdentification,
    /// Embedded a font.
    EmbeddedFont,
    /// Added output intent.
    AddedOutputIntent,
    /// Removed JavaScript.
    RemovedJavaScript,
    /// Removed encryption.
    RemovedEncryption,
    /// Flattened transparency.
    FlattenedTransparency,
    /// Removed embedded files.
    RemovedEmbeddedFiles,
    /// Added structure tree.
    AddedStructure,
    /// Fixed annotation appearance.
    FixedAnnotation,
    /// Added document language.
    AddedLanguage,
    /// Wrote the file as the earlier PDF version the level is based on.
    WroteEarlierPdfVersion,
    /// Removed alternate presentations and page presentation steps.
    RemovedAlternatePresentations,
}

/// Error during conversion.
#[derive(Debug, Clone)]
pub struct ConversionError {
    /// The error that could not be fixed.
    pub error_code: ErrorCode,
    /// Description of why it couldn't be fixed.
    pub reason: String,
}

impl ConversionError {
    /// Create a new conversion error.
    fn new(error_code: ErrorCode, reason: impl Into<String>) -> Self {
        Self {
            error_code,
            reason: reason.into(),
        }
    }
}

/// PDF/A converter for transforming documents to PDF/A compliance.
#[derive(Debug, Clone)]
pub struct PdfAConverter {
    /// Target PDF/A level.
    level: PdfALevel,
    /// Conversion configuration.
    config: ConversionConfig,
    /// Validator for checking compliance.
    validator: PdfAValidator,
}

impl PdfAConverter {
    /// Create a new PDF/A converter for the specified level.
    pub fn new(level: PdfALevel) -> Self {
        Self {
            level,
            config: ConversionConfig::default(),
            validator: PdfAValidator::new(),
        }
    }

    /// Set the conversion configuration.
    pub fn with_config(mut self, config: ConversionConfig) -> Self {
        self.config = config;
        self
    }

    /// Get the target PDF/A level.
    pub fn level(&self) -> PdfALevel {
        self.level
    }

    /// Convert a PDF document to PDF/A compliance.
    ///
    /// Internally builds a [`DocumentEditor`] from the document bytes, stages
    /// all mutations, commits them in a single save+reparse, then replaces the
    /// caller's document with the updated version.
    pub fn convert(&self, document: &mut PdfDocument) -> Result<ConversionResult> {
        // A document still locked by its password is refused before any
        // work: the conversion would read ciphertext throughout.
        if !document.is_authenticated() {
            return Err(crate::error::Error::EncryptedPdf);
        }
        // The conversion rewrites the whole document, so its bytes are read
        // whole: shared when in memory, read from the file otherwise.
        let mut editor = DocumentEditor::from_bytes(document.source_bytes()?)?;
        // A document opened with its password (or certificate) is converted
        // with that access; one not yet opened is refused at the save.
        editor.share_access_from(document)?;
        let result = self.convert_with_editor(&mut editor)?;
        // Commit staged changes and propagate the updated document to the caller.
        editor.commit_in_place()?;
        // The converted document keeps how the caller asked it to be read
        // (strict mode, page-read options): it replaces the caller's document.
        let parser_options = document.parser_options();
        let page_read_options = document.page_read_options();
        let mut converted = editor.into_source();
        converted.set_parser_options(parser_options);
        converted.set_page_read_options(page_read_options);
        *document = converted;
        Ok(result)
    }

    /// Core conversion logic operating on a [`DocumentEditor`].
    fn convert_with_editor(&self, editor: &mut DocumentEditor) -> Result<ConversionResult> {
        use std::collections::HashSet;

        let mut result = ConversionResult::new(self.level);
        let initial_validation = self.validator.validate(editor.source_mut(), self.level)?;

        // Nothing a check can see is wrong: there is nothing to convert. The
        // validation's own status says whether every rule was checked.
        if !initial_validation.has_errors() {
            result.success = true;
            result.validation = initial_validation;
            return Ok(result);
        }

        // Apply each fix once even if the same ErrorCode appears multiple times.
        let mut applied: HashSet<ErrorCode> = HashSet::new();
        let mut errors = initial_validation.errors;

        // Flattening replaces the whole document with page renders. A fix made
        // before it is thrown away with the old document (the XMP metadata
        // stream was), and the old document's errors — its unembedded fonts —
        // no longer describe the new one. So it goes first, and the rest is
        // fixed against what the flattened document is found to need.
        if let Some(transparency) = errors
            .iter()
            .find(|e| e.code == ErrorCode::TransparencyNotAllowed)
            .cloned()
        {
            let before = result.actions.len();
            self.try_fix_error(editor, &transparency, &mut result, &mut applied)?;
            let flattened = result.actions[before..]
                .iter()
                .any(|a| matches!(a.action_type, ActionType::FlattenedTransparency));
            if flattened {
                editor.commit_in_place()?;
                errors = self
                    .validator
                    .validate(editor.source_mut(), self.level)?
                    .errors;
            }
        }
        for error in &errors {
            self.try_fix_error(editor, error, &mut result, &mut applied)?;
        }

        // OutputIntents are required unconditionally for PDF/A-2/3.
        // The validator only reports DeviceColorWithoutIntent when it recognises
        // explicit RGB/CMYK operators, but many PDFs embed colour via images or
        // external graphics states that our content parser doesn't inspect.
        // Call add_output_intent always; it no-ops if OutputIntents already exists.
        if !applied.contains(&ErrorCode::MissingOutputIntent)
            && !applied.contains(&ErrorCode::DeviceColorWithoutIntent)
        {
            self.add_output_intent(editor, &mut result)?;
        }

        // Commit staged mutations so the validator reads the updated document.
        editor.commit_in_place()?;
        let mut final_validation = self.validator.validate(editor.source_mut(), self.level)?;

        // Some standard-14 fonts have no embeddable program with their
        // metrics on most systems. The `FontNotEmbedded` error stays — the
        // file is not PDF/A without the font — with a warning saying why
        // conversion could not fix it.
        explain_known_unembeddable_fonts(&mut final_validation);

        result.validation = final_validation.clone();
        result.success = !final_validation.has_errors();

        Ok(result)
    }

    /// Try to fix a compliance error.
    fn try_fix_error(
        &self,
        editor: &mut DocumentEditor,
        error: &ComplianceError,
        result: &mut ConversionResult,
        applied: &mut std::collections::HashSet<ErrorCode>,
    ) -> Result<()> {
        // FontNotEmbedded is location-specific (each font is a separate error);
        // all other codes are document-level and only need to be applied once.
        if error.code != ErrorCode::FontNotEmbedded && !applied.insert(error.code) {
            return Ok(());
        }
        match error.code {
            ErrorCode::MissingXmpMetadata
            | ErrorCode::MissingPdfaIdentification
            | ErrorCode::InvalidPdfaIdentification
            | ErrorCode::XmpMetadataMismatch => {
                self.write_pdfa_xmp(editor, result, error.code)?;
            },
            ErrorCode::FontNotEmbedded => {
                if self.config.embed_fonts {
                    self.embed_font(editor, error, result)?;
                } else {
                    result.add_error(ConversionError::new(
                        error.code,
                        "Font embedding disabled in configuration",
                    ));
                }
            },
            ErrorCode::MissingOutputIntent => {
                self.add_output_intent(editor, result)?;
            },
            ErrorCode::DeviceColorWithoutIntent => {
                self.add_output_intent(editor, result)?;
            },
            ErrorCode::JavaScriptNotAllowed => {
                if self.config.remove_javascript {
                    self.remove_javascript(editor, result)?;
                } else {
                    result.add_error(ConversionError::new(
                        error.code,
                        "JavaScript removal disabled in configuration",
                    ));
                }
            },
            ErrorCode::EncryptionNotAllowed => {
                if self.config.remove_encryption {
                    self.remove_encryption(editor, result)?;
                } else {
                    result.add_error(ConversionError::new(
                        error.code,
                        "Document is encrypted and encryption removal is disabled",
                    ));
                }
            },
            ErrorCode::TransparencyNotAllowed => {
                if self.config.flatten_transparency && !self.level.allows_transparency() {
                    self.flatten_transparency(editor, result)?;
                } else if !self.level.allows_transparency() {
                    result.add_error(ConversionError::new(
                        error.code,
                        "Transparency flattening disabled for PDF/A-1",
                    ));
                }
            },
            ErrorCode::AlternatePresentationNotAllowed => {
                self.remove_alternate_presentations(editor, result)?;
            },
            ErrorCode::EmbeddedFileNotAllowed => {
                if self.config.remove_embedded_files && !self.level.allows_embedded_files() {
                    self.remove_embedded_files(editor, result)?;
                } else if !self.level.allows_embedded_files() {
                    result.add_error(ConversionError::new(
                        error.code,
                        "Embedded file removal disabled",
                    ));
                }
            },
            ErrorCode::MissingDocumentStructure => {
                // Tagging is a statement about the content — which marks are
                // which structure elements — and cannot be made up: a
                // `/MarkInfo` and an empty structure tree over untagged
                // content is a shell a validator rejects.
                result.add_error(ConversionError::new(
                    error.code,
                    "The document is not tagged, and tagging cannot be added automatically; \
                     tag it at the source, or convert to a level b or u conformance level",
                ));
            },
            ErrorCode::MissingLanguage => {
                self.add_language(editor, result)?;
            },
            ErrorCode::MissingAppearanceStream => {
                self.fix_annotation_appearance(editor, error, result)?;
            },
            ErrorCode::FileStructureNotAllowed => {
                self.write_as_pdf14(editor, result)?;
            },
            // Errors that cannot be automatically fixed
            ErrorCode::FontMissingTables
            | ErrorCode::FontInvalidEncoding
            | ErrorCode::FontMissingToUnicode
            | ErrorCode::InvalidIccProfile
            | ErrorCode::IccProfileVersionMismatch
            | ErrorCode::InvalidImageColorSpace
            | ErrorCode::UnsupportedImageCompression
            | ErrorCode::LzwCompressionNotAllowed
            | ErrorCode::InvalidStructureTree
            | ErrorCode::MultimediaNotAllowed
            | ErrorCode::ExternalContentNotAllowed
            | ErrorCode::InvalidAnnotation
            | ErrorCode::InvalidAction
            | ErrorCode::LaunchActionNotAllowed
            | ErrorCode::MissingAfRelationship
            | ErrorCode::PostScriptNotAllowed
            | ErrorCode::ReferenceXObjectNotAllowed
            | ErrorCode::OptionalContentIssue
            | ErrorCode::UnreadableContent => {
                result.add_error(ConversionError::new(
                    error.code,
                    format!("Cannot automatically fix: {}", error.message),
                ));
            },
        }

        Ok(())
    }

    /// Write the document's XMP packet for the target level, from a parsed
    /// model of the packet it has (or an empty one): the PDF/A identification
    /// replaced, not appended beside an old one, `dc:format` set, and every
    /// property of a schema PDF/A does not predefine dropped (§6.7.8 would
    /// otherwise require an extension schema for it), which the action reports.
    fn write_pdfa_xmp(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
        fixed: ErrorCode,
    ) -> Result<()> {
        use crate::extractors::xmp::XmpExtractor;
        let mut catalog = load_catalog_for_edit(editor)?;
        let existing_ref = catalog.get("Metadata").and_then(Object::as_reference);
        let existing_xml = existing_ref
            .and_then(|r| editor.current_object(r))
            .and_then(|o| o.decode_stream_data().ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        let mut model = existing_xml
            .and_then(|xml| XmpExtractor::parse_xmp(&xml).ok().flatten())
            .unwrap_or_default();
        model.raw_xml = None;

        let mut dropped: Vec<String> = model
            .custom
            .keys()
            .filter(|k| !pdfa_predefined_property(k))
            .cloned()
            .collect();
        dropped.sort();
        for key in &dropped {
            model.custom.remove(key);
        }
        model.custom.remove("pdfaid:amd");
        model
            .custom
            .insert("pdfaid:part".to_string(), self.level.xmp_part().to_string());
        model
            .custom
            .insert("pdfaid:conformance".to_string(), self.level.xmp_conformance().to_string());
        model.dc_format = Some("application/pdf".to_string());
        mirror_info_into_xmp(&super::validators::info_entries(editor.source()), &mut model);

        let xmp_bytes = crate::writer::XmpWriter::new(model).build_bytes();
        let mut stream_dict = std::collections::HashMap::new();
        stream_dict.insert("Type".to_string(), Object::Name("Metadata".to_string()));
        stream_dict.insert("Subtype".to_string(), Object::Name("XML".to_string()));
        stream_dict.insert("Length".to_string(), Object::Integer(xmp_bytes.len() as i64));
        // No /Filter: PDF/A requires the XMP stream in plain text.
        let stream = Object::Stream {
            dict: stream_dict,
            data: bytes::Bytes::from(xmp_bytes),
        };
        let action_type = match existing_ref {
            Some(r) => {
                editor.insert_modified(r.id, stream);
                ActionType::AddedPdfaIdentification
            },
            None => {
                let xmp_id = editor.alloc_id();
                editor.insert_modified(xmp_id, stream);
                catalog
                    .insert("Metadata".to_string(), Object::Reference(ObjectRef::new(xmp_id, 0)));
                let catalog_id = catalog_object_id(editor)?;
                editor.insert_modified(catalog_id, Object::Dictionary(catalog));
                ActionType::AddedXmpMetadata
            },
        };
        let mut message = format!(
            "Wrote XMP metadata identifying PDF/A-{}{}",
            self.level.xmp_part(),
            self.level.xmp_conformance().to_lowercase()
        );
        if !dropped.is_empty() {
            message.push_str(&format!(
                "; dropped properties of schemas PDF/A does not predefine: {}",
                dropped.join(", ")
            ));
        }
        result.add_action(ConversionAction::new(action_type, message).with_fixed_error(fixed));
        Ok(())
    }

    /// Font embedding requires the `rendering` feature (provides fontdb).
    fn embed_font(
        &self,
        _editor: &mut DocumentEditor,
        error: &ComplianceError,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let font_name = error.location.as_deref().unwrap_or("Unknown");
        result.add_error(ConversionError::new(
            ErrorCode::FontNotEmbedded,
            format!(
                "Font '{}' cannot be embedded without the `rendering` feature \
                 (rebuild with --features rendering)",
                font_name
            ),
        ));
        Ok(())
    }

    /// Write a real /OutputIntents array with an embedded sRGB ICC profile stream.
    fn add_output_intent(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let mut catalog = load_catalog_for_edit(editor)?;
        // ISO 19005-2 §6.2.3: the intent is /S /GTS_PDFA1 with an embedded
        // profile, and every intent embedding a profile embeds the same one.
        // An intent of another kind — a PDF/X file's GTS_PDFX — does not
        // count, but its profile characterises the document's colours, so the
        // PDF/A intent shares it.
        if crate::compliance::validators::pdfa_output_intent_channels(editor.source(), &catalog)
            .is_some()
        {
            return Ok(());
        }
        let mut existing: Vec<Object> = match catalog.get("OutputIntents") {
            Some(Object::Array(a)) => a.clone(),
            Some(Object::Reference(r)) => match editor.current_object(*r) {
                Some(Object::Array(a)) => a,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let shared_profile = existing.iter().find_map(|intent| {
            let intent = match intent {
                Object::Reference(r) => editor.current_object(*r)?,
                other => other.clone(),
            };
            let intent = intent.as_dict()?;
            let profile = intent.get("DestOutputProfile")?.as_reference()?;
            let identifier = intent
                .get("OutputConditionIdentifier")
                .and_then(|i| i.as_string())
                .map(|i| String::from_utf8_lossy(i).into_owned())
                .unwrap_or_else(|| "Custom".to_string());
            Some((profile, identifier))
        });

        let (profile_ref, condition) = match shared_profile {
            Some((profile, identifier)) => (profile, identifier),
            None => {
                // With no profile to share and none configured, a document
                // drawn in DeviceCMYK and no DeviceRGB needs a CMYK one; an
                // sRGB intent would describe its device colours wrongly.
                if self.config.icc_profile.is_none() {
                    use crate::compliance::colour_use::{colour_uses, Family};
                    let (uses, _) = colour_uses(editor.source());
                    let cmyk = uses.iter().any(|u| u.family == Family::DeviceCmyk);
                    let rgb = uses.iter().any(|u| u.family == Family::DeviceRgb);
                    if cmyk && !rgb {
                        result.add_error(ConversionError::new(
                            ErrorCode::MissingOutputIntent,
                            "the document is drawn in DeviceCMYK; its output intent needs a \
                             CMYK ICC profile, which is not built in — supply one with \
                             ConversionConfig::icc_profile",
                        ));
                        return Ok(());
                    }
                }
                let icc_bytes: Vec<u8> = self
                    .config
                    .icc_profile
                    .clone()
                    .unwrap_or_else(|| Self::get_srgb_icc_profile().to_vec());

                // Build the ICC profile stream — uncompressed; PDF/A allows but
                // does not require compression here and plaintext is simplest
                // for validation.
                let mut icc_dict = std::collections::HashMap::new();
                icc_dict
                    .insert("N".to_string(), Object::Integer(icc_channel_count(&icc_bytes) as i64));
                icc_dict.insert("Length".to_string(), Object::Integer(icc_bytes.len() as i64));
                let icc_stream = Object::Stream {
                    dict: icc_dict,
                    data: bytes::Bytes::from(icc_bytes),
                };
                let icc_id = editor.alloc_id();
                editor.insert_modified(icc_id, icc_stream);
                (ObjectRef::new(icc_id, 0), "sRGB IEC61966-2.1".to_string())
            },
        };

        // Build the OutputIntent dictionary.
        let mut oi = std::collections::HashMap::new();
        oi.insert("Type".to_string(), Object::Name("OutputIntent".to_string()));
        oi.insert("S".to_string(), Object::Name("GTS_PDFA1".to_string()));
        oi.insert("OutputConditionIdentifier".to_string(), Object::text_string(&condition));
        oi.insert("RegistryName".to_string(), Object::text_string("http://www.color.org"));
        oi.insert("Info".to_string(), Object::text_string(&condition));
        oi.insert("DestOutputProfile".to_string(), Object::Reference(profile_ref));

        existing.push(Object::Dictionary(oi));
        catalog.insert("OutputIntents".to_string(), Object::Array(existing));
        let cat_id = catalog_object_id(editor)?;
        editor.insert_modified(cat_id, Object::Dictionary(catalog));

        result.add_action(
            ConversionAction::new(
                ActionType::AddedOutputIntent,
                format!("Added a GTS_PDFA1 OutputIntent ({condition})"),
            )
            .with_fixed_error(ErrorCode::MissingOutputIntent),
        );
        Ok(())
    }

    /// Write the file as PDF 1.4, as PDF/A-1 requires (ISO 19005-1 §6.1.2):
    /// the header declares 1.4 and the catalog's `/Version` is removed. The
    /// full rewrite already writes a cross-reference table and no object
    /// streams. Content using later features is its own validation error.
    fn write_as_pdf14(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        editor.set_output_version((1, 4));
        let mut catalog = load_catalog_for_edit(editor)?;
        if catalog.remove("Version").is_some() {
            let cat_id = catalog_object_id(editor)?;
            editor.insert_modified(cat_id, Object::Dictionary(catalog));
        }
        result.add_action(
            ConversionAction::new(
                ActionType::WroteEarlierPdfVersion,
                "Wrote the file as PDF 1.4 (header, no catalog /Version, a cross-reference \
                 table, no object streams)",
            )
            .with_fixed_error(ErrorCode::FileStructureNotAllowed),
        );
        Ok(())
    }

    /// Remove JavaScript from /Names/JavaScript, /OpenAction (if JS), and /AA entries.
    fn remove_javascript(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let mut touched = false;

        // 1. /Names /JavaScript tree
        if let Some((mut names, names_id)) = load_names_for_edit(editor)? {
            if names.remove("JavaScript").is_some() {
                store_names(editor, names, names_id)?;
                touched = true;
            }
        }

        // 2. Every JavaScript action wherever it is attached — the catalog,
        //    pages, annotations, form fields, outline items — including one a
        //    /Next chain reaches (§12.6). A trigger is removed with its chain.
        let catalog = load_catalog_for_edit(editor)?;
        let page_refs = editor.source().all_page_refs().unwrap_or_default();
        let found: Vec<(OwnerSite, Vec<Trigger>)> = {
            let load = |r: ObjectRef| editor.current_object(r);
            actions::action_owners(&catalog, &page_refs, &load)
                .into_iter()
                .filter_map(|owner| {
                    let triggers = actions::triggers_reaching(&owner.dict, "JavaScript", &load);
                    (!triggers.is_empty()).then_some((owner.site, triggers))
                })
                .collect()
        };
        for (site, triggers) in found {
            // Each edit re-reads its object as staged so far, so two edits of
            // one object — a page's /AA and an annotation written into its
            // /Annots — both land.
            editor.remove_action_triggers(site, &triggers)?;
            touched = true;
        }

        if touched {
            result.add_action(
                ConversionAction::new(
                    ActionType::RemovedJavaScript,
                    "Removed JavaScript actions from /Names and from every action trigger",
                )
                .with_fixed_error(ErrorCode::JavaScriptNotAllowed),
            );
        }
        Ok(())
    }

    /// Strip the /Encrypt marker from the trailer.
    ///
    /// Safe only when content streams are already accessible — the editor's
    /// `write_full_to_writer` never writes /Encrypt unless `SaveOptions::encryption`
    /// is set, so converted output will be unencrypted as long as the source bytes
    /// were readable (i.e. no password required).
    fn remove_encryption(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        // Probe: if we can read page content the source was decrypted.
        if editor.source_mut().get_page_content_data(0).is_err() {
            result.add_error(ConversionError::new(
                ErrorCode::EncryptionNotAllowed,
                "Document content is inaccessible; cannot strip encryption safely",
            ));
            return Ok(());
        }
        // The editor's save path already omits /Encrypt from the new trailer
        // (write_full_to_writer only adds /Encrypt when SaveOptions::encryption is set).
        // No additional mutation is required — just record the action.
        result.add_action(
            ConversionAction::new(
                ActionType::RemovedEncryption,
                "Encryption marker will be absent from the saved output",
            )
            .with_fixed_error(ErrorCode::EncryptionNotAllowed),
        );
        Ok(())
    }

    /// Transparency flattening requires the `rendering` feature.
    fn flatten_transparency(
        &self,
        _editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        result.add_error(ConversionError::new(
            ErrorCode::TransparencyNotAllowed,
            "Transparency flattening requires the `rendering` feature; use PDF/A-2b or -3b \
             (which allow transparency) or rebuild with --features rendering",
        ));
        Ok(())
    }

    /// Remove /EmbeddedFiles from the /Names dictionary.
    fn remove_embedded_files(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let removed = if let Some((mut names, names_id)) = load_names_for_edit(editor)? {
            if names.remove("EmbeddedFiles").is_some() {
                store_names(editor, names, names_id)?;
                true
            } else {
                false
            }
        } else {
            false
        };

        if removed {
            result.add_action(
                ConversionAction::new(
                    ActionType::RemovedEmbeddedFiles,
                    "Removed /EmbeddedFiles from /Names",
                )
                .with_fixed_error(ErrorCode::EmbeddedFileNotAllowed),
            );
        }
        Ok(())
    }

    /// Drop /AlternatePresentations from /Names and /PresSteps from every
    /// page (ISO 19005-2 §6.10). Neither changes what a page shows: a
    /// slideshow and presentation steps are alternatives to the page content.
    fn remove_alternate_presentations(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let mut removed = Vec::new();
        if let Some((mut names, names_id)) = load_names_for_edit(editor)? {
            if names.remove("AlternatePresentations").is_some() {
                store_names(editor, names, names_id)?;
                removed.push("/AlternatePresentations from /Names");
            }
        }
        let page_refs = editor.source().all_page_refs()?;
        let mut pages = 0;
        for r in page_refs {
            if let Some(Object::Dictionary(mut page)) = editor.current_object(r) {
                if page.remove("PresSteps").is_some() {
                    editor.insert_modified(r.id, Object::Dictionary(page));
                    pages += 1;
                }
            }
        }
        let steps = format!("/PresSteps from {pages} page(s)");
        if pages > 0 {
            removed.push(&steps);
        }
        if !removed.is_empty() {
            result.add_action(
                ConversionAction::new(
                    ActionType::RemovedAlternatePresentations,
                    format!("Removed {}", removed.join(" and ")),
                )
                .with_fixed_error(ErrorCode::AlternatePresentationNotAllowed),
            );
        }
        Ok(())
    }

    /// Set /Lang on the catalog (default "en").
    fn add_language(
        &self,
        editor: &mut DocumentEditor,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let mut catalog = load_catalog_for_edit(editor)?;
        if !catalog.contains_key("Lang") {
            catalog.insert("Lang".to_string(), Object::text_string("en"));
            let cat_id = catalog_object_id(editor)?;
            editor.insert_modified(cat_id, Object::Dictionary(catalog));
        }
        result.add_action(
            ConversionAction::new(ActionType::AddedLanguage, "Set catalog /Lang to 'en'")
                .with_fixed_error(ErrorCode::MissingLanguage),
        );
        Ok(())
    }

    /// Annotation appearance generation requires the `rendering` feature.
    fn fix_annotation_appearance(
        &self,
        _editor: &mut DocumentEditor,
        error: &ComplianceError,
        result: &mut ConversionResult,
    ) -> Result<()> {
        let location = error.location.as_deref().unwrap_or("annotation");
        result.add_error(ConversionError::new(
            ErrorCode::MissingAppearanceStream,
            format!(
                "Cannot generate appearance stream for {} — rebuild with \
                 --features rendering to enable annotation appearance synthesis",
                location
            ),
        ));
        Ok(())
    }

    /// A fresh XMP packet for PDF/A: the identification and `dc:format`, as
    /// [`write_pdfa_xmp`](Self::write_pdfa_xmp) writes it for a document with
    /// none.
    #[cfg(test)]
    fn generate_xmp_metadata(&self) -> String {
        let mut model = crate::extractors::xmp::XmpMetadata::new();
        model
            .custom
            .insert("pdfaid:part".to_string(), self.level.xmp_part().to_string());
        model
            .custom
            .insert("pdfaid:conformance".to_string(), self.level.xmp_conformance().to_string());
        model.dc_format = Some("application/pdf".to_string());
        crate::writer::XmpWriter::new(model).build()
    }

    /// Get the sRGB ICC profile data.
    pub fn get_srgb_icc_profile() -> &'static [u8] {
        // Minimal sRGB ICC profile header (would be replaced with full profile)
        // In a production implementation, this would be the complete sRGB profile
        include_bytes!("srgb_profile_placeholder.bin")
    }
}

/// Resolve the catalog's object ID from the trailer `/Root` entry.
fn catalog_object_id(editor: &DocumentEditor) -> Result<u32> {
    use crate::error::Error;
    editor
        .source()
        .trailer()
        .as_dict()
        .and_then(|d| d.get("Root"))
        .and_then(|r| r.as_reference())
        .map(|r| r.id)
        .ok_or_else(|| Error::InvalidPdf("Trailer missing /Root reference".to_string()))
}

/// Load the catalog dictionary for editing.
///
/// Prefers any already-staged version in `editor.modified_objects` so that
/// multiple fix methods in the same conversion run compose correctly.
fn load_catalog_for_edit(
    editor: &mut DocumentEditor,
) -> Result<std::collections::HashMap<String, Object>> {
    use crate::error::Error;
    let catalog_id = catalog_object_id(editor)?;
    if let Some(staged) = editor.get_modified(catalog_id) {
        if let Some(d) = staged.as_dict() {
            return Ok(d.clone());
        }
    }
    editor
        .source()
        .load_object(ObjectRef::new(catalog_id, 0))?
        .as_dict()
        .cloned()
        .ok_or_else(|| Error::InvalidPdf("Catalog is not a dictionary".to_string()))
}

/// Load the /Names dictionary for editing, returning `(dict, indirect_id)`.
///
/// `indirect_id == 0` signals the Names dict is inline in the catalog; callers
/// must use `store_names` which routes to `load_catalog_for_edit` in that case.
fn load_names_for_edit(
    editor: &mut DocumentEditor,
) -> Result<Option<(std::collections::HashMap<String, Object>, u32)>> {
    let catalog = load_catalog_for_edit(editor)?;
    let names_obj = match catalog.get("Names") {
        Some(o) => o.clone(),
        None => return Ok(None),
    };
    match names_obj {
        Object::Reference(r) => {
            let id = r.id;
            if let Some(staged) = editor.get_modified(id) {
                if let Some(d) = staged.as_dict() {
                    return Ok(Some((d.clone(), id)));
                }
            }
            match editor.source().load_object(r) {
                Ok(Object::Dictionary(d)) => Ok(Some((d, id))),
                _ => Ok(None),
            }
        },
        Object::Dictionary(d) => Ok(Some((d, 0))),
        _ => Ok(None),
    }
}

/// Persist a (possibly modified) Names dict back to the editor.
///
/// When `names_id == 0` the dict was inline; it is re-embedded into the catalog.
/// When the dict is empty after removals the /Names entry is dropped entirely.
fn store_names(
    editor: &mut DocumentEditor,
    names: std::collections::HashMap<String, Object>,
    names_id: u32,
) -> Result<()> {
    if names_id == 0 {
        let mut catalog = load_catalog_for_edit(editor)?;
        if names.is_empty() {
            catalog.remove("Names");
        } else {
            catalog.insert("Names".to_string(), Object::Dictionary(names));
        }
        let cat_id = catalog_object_id(editor)?;
        editor.insert_modified(cat_id, Object::Dictionary(catalog));
    } else if names.is_empty() {
        // Remove the /Names reference from catalog.
        let mut catalog = load_catalog_for_edit(editor)?;
        catalog.remove("Names");
        let cat_id = catalog_object_id(editor)?;
        editor.insert_modified(cat_id, Object::Dictionary(catalog));
    } else {
        editor.insert_modified(names_id, Object::Dictionary(names));
    }
    Ok(())
}

/// Parse the number of colorant channels from an ICC profile header (bytes 16–19).
/// Falls back to 3 (sRGB) when the profile is too short or the color space is unknown.
fn icc_channel_count(icc: &[u8]) -> i32 {
    // ICC.1 §7.2.6: colour space field is a 4-byte ASCII string at offset 16.
    if icc.len() < 20 {
        return 3;
    }
    match &icc[16..20] {
        b"XYZ " | b"Lab " | b"RGB " | b"Luv " | b"YCbr" | b"Yxy " => 3,
        b"CMYK" => 4,
        b"GRAY" => 1,
        b"HSV " | b"HLS " => 3,
        b"CMY " => 3,
        b"2CLR" => 2,
        b"3CLR" => 3,
        b"4CLR" => 4,
        b"5CLR" => 5,
        b"6CLR" => 6,
        b"7CLR" => 7,
        b"8CLR" => 8,
        _ => 3,
    }
}

/// Set the XMP equivalents of the Info entries to the Info values (ISO
/// 19005-1 §6.7.3, Table 1), the dates rewritten in XMP's form. The Info
/// dictionary is carried through conversion unchanged, so it is what the XMP
/// must agree with.
fn mirror_info_into_xmp(
    info: &[(String, String)],
    model: &mut crate::extractors::xmp::XmpMetadata,
) {
    use super::dates::{parse_pdf_date, to_xmp_date};
    for (key, value) in info {
        let value = value.clone();
        match key.as_str() {
            "Title" => model.dc_title = Some(value),
            "Author" => model.dc_creator = vec![value],
            "Subject" => model.dc_description = Some(value),
            "Keywords" => model.pdf_keywords = Some(value),
            "Creator" => model.xmp_creator_tool = Some(value),
            "Producer" => model.pdf_producer = Some(value),
            "CreationDate" => {
                if let Some(d) = parse_pdf_date(&value) {
                    model.xmp_create_date = Some(to_xmp_date(d));
                }
            },
            "ModDate" => {
                if let Some(d) = parse_pdf_date(&value) {
                    model.xmp_modify_date = Some(to_xmp_date(d));
                }
            },
            _ => {},
        }
    }
}

/// Whether the XMP property `key` belongs to a schema PDF/A predefines — the
/// XMP specification's schemas and PDF/A's own identification — and so needs
/// no extension schema (ISO 19005-1 §6.7.8, ISO 19005-2 §6.6.2.3.2).
fn pdfa_predefined_property(key: &str) -> bool {
    matches!(
        key.split_once(':').map(|(prefix, _)| prefix),
        Some(
            "dc" | "xmp"
                | "xmpRights"
                | "xmpMM"
                | "xmpBJ"
                | "xmpTPg"
                | "xmpDM"
                | "pdf"
                | "photoshop"
                | "crs"
                | "tiff"
                | "exif"
                | "aux"
                | "pdfaid"
        )
    )
}

/// Quick conversion function for common use cases.
///
/// # Example
///
/// ```ignore
/// use pdf_oxide::compliance::{convert_to_pdf_a, PdfALevel};
///
/// let result = convert_to_pdf_a(&mut document, PdfALevel::A2b)?;
/// if result.success {
///     println!("Conversion successful");
/// }
/// ```
pub fn convert_to_pdf_a(document: &mut PdfDocument, level: PdfALevel) -> Result<ConversionResult> {
    PdfAConverter::new(level).convert(document)
}

/// Standard-14 PostScript font names that have no open-source equivalent
/// reachable from `SYSTEM_FONTDB` / URW Base35 and therefore cannot be
/// embedded by `embed_font`. An earlier report.
///
/// `Symbol` is the headline case — its glyph repertoire is symbolic
/// (Greek letters, math operators, arrows), not Latin, and URW++'s
/// closest analogue (`StandardSymbolsPS`) doesn't ship in the standard
/// `urw-base35-fonts` distribution. `ZapfDingbats` is the same shape of
/// problem and shows the same symptom on PDFs that use it.
const KNOWN_UNEMBEDDABLE_FONTS: &[&str] = &["Symbol", "ZapfDingbats"];

/// Explain each `FontNotEmbedded` error for a known-unembeddable Standard 14
/// font with a warning saying why conversion could not fix it. The error
/// stays and so does non-compliance: ISO 19005 has no exemption from font
/// embedding, and a validator fails the file whatever the reason the
/// program was unavailable.
fn explain_known_unembeddable_fonts(validation: &mut crate::compliance::types::ValidationResult) {
    use crate::compliance::types::{ComplianceWarning, ErrorCode, WarningCode};

    let explanations: Vec<ComplianceWarning> = validation
        .errors
        .iter()
        .filter(|e| {
            e.code == ErrorCode::FontNotEmbedded
                && e.location
                    .as_deref()
                    .is_some_and(is_known_unembeddable_font)
        })
        .map(|err| {
            let mut warning = ComplianceWarning::new(
                WarningCode::KnownUnembeddableFont,
                format!(
                    "{}: no embeddable program with this font's metrics was found, so \
                     conversion could not embed it",
                    err.message
                ),
            );
            if let Some(loc) = &err.location {
                warning = warning.with_location(loc.clone());
            }
            warning
        })
        .collect();
    validation.warnings.extend(explanations);
}

/// Exact-match (with subset-prefix tolerance) check that a font's
/// PostScript name is one of the known-unembeddable Standard14 fonts.
///
/// PDF subset fonts use the `ABCDEF+FontName` convention (six tag chars,
/// plus sign, base name). We accept either the exact base name or a
/// `+BaseName` suffix; plain substring matching would mis-match
/// arbitrary fonts like `MySymbolFont` or `ZapfDingbatsITC`.
fn is_known_unembeddable_font(name: &str) -> bool {
    KNOWN_UNEMBEDDABLE_FONTS
        .iter()
        .any(|&base| name == base || name.split('+').next_back() == Some(base))
}

#[cfg(test)]
#[path = "_tests/converter__tests.rs"]
mod tests;
