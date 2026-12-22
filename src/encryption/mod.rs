//! PDF encryption support.
//!
//! This module implements PDF encryption/decryption according to the PDF specification
//! (ISO 32000-1:2008, Section 7.6). It supports:
//!
//! - RC4 encryption (40-bit and 128-bit) for PDF 1.4-1.5
//! - AES encryption (128-bit and 256-bit) for PDF 1.6+
//! - Standard Security Handler (password validation, permissions)
//!
//! # Encryption Algorithms
//!
//! ## RC4 (PDF 1.4-1.5)
//! - RC4-40: 40-bit key length (weak, legacy)
//! - RC4-128: 128-bit key length
//!
//! ## AES (PDF 1.6+)
//! - AES-128: 128-bit key length with CBC mode
//! - AES-256: 256-bit key length with CBC mode (PDF 2.0)
//!
//! # Security Considerations
//!
//! - RC4-40 is cryptographically weak and should only be used for legacy documents
//! - Password validation uses constant-time comparison to prevent timing attacks
//! - Key derivation follows PDF specification algorithms (using MD5 or SHA-256)
//!
//! # References
//!
//! - PDF Spec Section 7.6: Encryption
//! - PDF Spec Section 7.6.3: Standard Security Handler
//! - PDF Spec Section 7.6.5: Algorithm 2 (Key Derivation)

use crate::error::{Error, Result};
use crate::object::Object;

mod aes;
pub(crate) mod algorithms;
mod handler;
mod saslprep;
mod saslprep_unassigned;
// `pub(crate)` so the `crypto::RustCryptoProvider::SymmetricCipher`
// impl in `src/crypto/rust_provider.rs` can call
// `rc4::rc4_crypt_impl` (the cipher-only entry point that does NOT
// re-route through the active provider, breaking the
// `provider.rc4() → rc4_crypt → provider.rc4()` cycle). RC4 is
// required by PDF Standard Security Handler R≤4 (ISO 32000-1 §7.6.3).
pub(crate) mod rc4;
pub use handler::EncryptionHandler;

/// A fresh MD5 hasher for the ISO 32000-1 §7.6.3 Standard-Security-
/// Handler password key-derivation, obtained through the active
/// [`crate::crypto`] provider (Phase C).
///
/// Routing the *primitive* through the provider — not just the
/// operation gate in [`handler::EncryptionHandler::new`] /
/// [`write_handler`] — lets a `strict`/`fips-strict`
/// `SecurityPolicy` (or a FIPS provider) deny weak-crypto key
/// derivation at the boundary it actually happens, closing the
/// "operation-gated but primitive-ungated" gap (feature-230 §3.5 risk
/// table). Under the default `compat` policy the returned hasher is
/// the same `md5::Md5`, so every existing encrypted PDF still decrypts
/// and newly written ones are **byte-for-byte unchanged**.
///
/// The *non-security* opaque MD5 uses — the file identifier
/// ([`generate_file_id`]) and the embedded-file `/CheckSum`
/// (`writer::embedded_files`) — are deliberately **not** routed here:
/// they are not security decisions, and `AlgorithmUse` has no
/// non-security variant, so gating them would make a strict policy
/// refuse to write otherwise-compliant AES-256 documents. They remain
/// direct `md5` calls (feature-230 §2.2).
///
/// # Errors
/// Maps the provider/policy denial
/// ([`crate::crypto::Error::AlgorithmNotPermitted`]) to a clear
/// [`Error::InvalidPdf`], consistent with the existing R≤4 / legacy
/// rejection messages in this module.
pub(crate) fn md5_kdf_hasher() -> Result<Box<dyn crate::crypto::Hasher>> {
    crate::crypto::active()
        .hasher(crate::crypto::HashAlgorithm::Md5)
        .map_err(|e| {
            Error::InvalidPdf(format!(
                "MD5 key derivation is not permitted by the active crypto \
                 policy/provider (ISO 32000-1 §7.6.3 Standard Security \
                 Handler, R≤4): {e}"
            ))
        })
}

/// Encryption algorithm used in the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum Algorithm {
    /// No encryption
    None,
    /// RC4 with 40-bit key (PDF 1.4, V=1, R=2)
    RC4_40,
    /// RC4 with 128-bit key (PDF 1.5, V=2, R=3)
    Rc4_128,
    /// AES with 128-bit key in CBC mode (PDF 1.6, V=4, R=4)
    Aes128,
    /// AES with 256-bit key in CBC mode (PDF 2.0, V=5, R=5/6)
    Aes256,
}

impl Algorithm {
    /// Check if this is an AES algorithm.
    pub fn is_aes(&self) -> bool {
        matches!(self, Algorithm::Aes128 | Algorithm::Aes256)
    }
}

/// PDF encryption dictionary (/Encrypt entry in trailer).
///
/// PDF Spec: Section 7.6.1 - General
#[derive(Debug, Clone)]
pub struct EncryptDict {
    /// Algorithm version (V): 1=RC4-40, 2=RC4-128, 4=AES-128, 5=AES-256
    pub version: u32,
    /// Key length in bits (Length): 40-128 for RC4, 128/256 for AES
    pub length: Option<u32>,
    /// Revision number (R): 2, 3, 4, 5, or 6
    pub revision: u32,
    /// Owner password hash (O): 32 or 48 bytes
    pub owner_password: Vec<u8>,
    /// User password hash (U): 32 or 48 bytes
    pub user_password: Vec<u8>,
    /// User permissions (P): 32-bit integer
    pub permissions: i32,
    /// Encrypt metadata flag (EncryptMetadata): true by default
    pub encrypt_metadata: bool,
    /// Additional encryption parameters (for V=5/R=6)
    pub owner_encryption: Option<Vec<u8>>, // OE
    /// User encryption key (UE entry, for V=5/R=6)
    pub user_encryption: Option<Vec<u8>>, // UE
    /// Encrypted permissions (Perms entry, for V=5/R=6)
    pub perms: Option<Vec<u8>>, // Perms (encrypted permissions)
    /// Stream crypt filter method (CFM from /CF dictionary, for V=4).
    /// "V2" = RC4-128, "AESV2" = AES-128. None means not specified (defaults to AES-128).
    pub stream_crypt_method: Option<String>,
    /// The `/CFM` of the crypt filter `/StrF` names (V=4): strings may be
    /// encrypted by another method than streams (§7.6.5 Table 20).
    pub string_crypt_method: Option<String>,
    /// Whether streams are left as they are: `/StmF` is `/Identity` (its
    /// default, §7.6.5 Table 20) on a crypt-filter document (V ≥ 4). A file
    /// that encrypts only its embedded files (`/EFF /StdCF`) says so this
    /// way, and its pages need no key. Always false below V 4, where
    /// everything is encrypted.
    pub streams_identity: bool,
    /// Whether strings are left as they are: `/StrF` is `/Identity`.
    pub strings_identity: bool,
    /// The `/CFM` of the crypt filter `/EFF` names (V=4): embedded file
    /// streams may be encrypted by another filter than other streams
    /// (§7.6.5 Table 20).
    pub embedded_file_crypt_method: Option<String>,
    /// Whether embedded file streams are left as they are: `/EFF` is
    /// `/Identity`, or is absent and `/StmF` is.
    pub embedded_files_identity: bool,
    /// Each named crypt filter of `/CF` with its `/CFM` (§7.6.5, Table
    /// 25), for streams that name one with a `/Crypt` filter (§7.4.10).
    pub crypt_filter_methods: std::collections::HashMap<String, String>,
}

impl EncryptDict {
    /// Parse an encryption dictionary from a PDF object.
    ///
    /// PDF Spec: Section 7.6.1 - General
    pub fn from_object(obj: &Object) -> Result<Self> {
        let dict = obj
            .as_dict()
            .ok_or_else(|| Error::InvalidPdf("Encrypt entry is not a dictionary".to_string()))?;

        // Extract required fields
        let filter = dict
            .get("Filter")
            .and_then(|o| o.as_name())
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /Filter".to_string()))?
            .to_string();
        // A public-key security handler (§7.6.4) has no /O or /U; it holds
        // /Recipients, and decrypting it needs the private key of one of
        // them. Say so, rather than failing on the first Standard-handler
        // field it lacks.
        if filter != "Standard" {
            let sub = dict
                .get("SubFilter")
                .and_then(|o| o.as_name())
                .map(|n| format!(" ({n})"))
                .unwrap_or_default();
            // The document is valid; the handler is one this library does
            // not implement, which is Unsupported, not an invalid file.
            return Err(Error::Unsupported(format!(
                "Encrypt dictionary uses the /{filter} security handler{sub}, which \
                 needs a recipient's certificate and private key; only the Standard \
                 (password) handler can open a document without them"
            )));
        }

        let version = dict
            .get("V")
            .and_then(|o| match o {
                Object::Integer(i) => Some(*i as u32),
                _ => None,
            })
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /V".to_string()))?;

        let revision = dict
            .get("R")
            .and_then(|o| match o {
                Object::Integer(i) => Some(*i as u32),
                _ => None,
            })
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /R".to_string()))?;

        let owner_password = dict
            .get("O")
            .and_then(|o| o.as_string())
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /O".to_string()))?
            .to_vec();

        let user_password = dict
            .get("U")
            .and_then(|o| o.as_string())
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /U".to_string()))?
            .to_vec();

        let permissions = dict
            .get("P")
            .and_then(|o| match o {
                Object::Integer(i) => Some(*i as i32),
                _ => None,
            })
            .ok_or_else(|| Error::InvalidPdf("Encrypt dictionary missing /P".to_string()))?;

        // Table 20's /Length; with none, on a crypt-filter document the
        // stream filter's own /Length (Table 25). The Standard handler is
        // widely written with that one in bytes (16 for 128 bits), so a
        // value under 40 is read as bytes, as pdf.js reads it.
        //
        // Table 20 bounds /Length at versions 2 and 3 to a multiple of 8 from
        // 40 to 128. A value outside that would derive a key of another
        // length — /Length 0 an empty one — that no password authenticates,
        // and the file would read as locked by a wrong password. Such a
        // value is not used: 128 bits is, the only length that files with
        // revision 3 have in practice, or 40 before it. The substitution is
        // reported.
        let length = dict
            .get("Length")
            .and_then(|o| match o {
                Object::Integer(i) => Some(*i),
                _ => None,
            })
            .and_then(|declared| {
                let in_range = (40..=128).contains(&declared) && declared % 8 == 0;
                if (2..=3).contains(&version) && !in_range {
                    let likely = if revision >= 3 { 128 } else { 40 };
                    let message = format!(
                        "Encrypt dictionary /Length {declared} is not a multiple of 8 from \
                         40 to 128; the key is derived with a length of {likely} bits"
                    );
                    log::warn!("{message}");
                    crate::extractors::warnings::push_global_warning(
                        crate::extractors::warnings::Warning {
                            category: crate::extractors::warnings::WarningCategory::Encryption,
                            page: None,
                            message,
                        },
                    );
                    return Some(likely);
                }
                u32::try_from(declared).ok()
            })
            .or_else(|| {
                if version != 4 {
                    return None;
                }
                let stmf = dict.get("StmF").and_then(|o| o.as_name())?;
                let l = dict
                    .get("CF")?
                    .as_dict()?
                    .get(stmf)?
                    .as_dict()?
                    .get("Length")?
                    .as_integer()?;
                let l = u32::try_from(l).ok()?;
                Some(if l < 40 { l * 8 } else { l })
            });

        let encrypt_metadata = dict
            .get("EncryptMetadata")
            .and_then(|o| match o {
                Object::Boolean(b) => Some(*b),
                _ => None,
            })
            .unwrap_or(true);

        // V=5/R=6 additional fields
        let owner_encryption = dict
            .get("OE")
            .and_then(|o| o.as_string())
            .map(|s| s.to_vec());

        let user_encryption = dict
            .get("UE")
            .and_then(|o| o.as_string())
            .map(|s| s.to_vec());

        let perms = dict
            .get("Perms")
            .and_then(|o| o.as_string())
            .map(|s| s.to_vec());

        // V=4: Parse /CF crypt filter dictionary to determine the actual algorithm.
        // /StmF names the crypt filter for streams; look up its /CFM entry.
        // CFM "V2" = RC4-128, "AESV2" = AES-128 (PDF Spec Table 25).
        // Table 20: /StmF and /StrF default to /Identity, and /EFF to the
        // filter /StmF names.
        let filter_name = |key: &str| -> &str {
            let named = dict.get(key).and_then(|o| o.as_name());
            match (key, named) {
                (_, Some(name)) => name,
                ("EFF", None) => dict
                    .get("StmF")
                    .and_then(|o| o.as_name())
                    .unwrap_or("Identity"),
                _ => "Identity",
            }
        };
        let crypt_method_of = |key: &str| -> Option<String> {
            if version != 4 {
                return None;
            }
            let filter_name = filter_name(key);
            dict.get("CF")
                .and_then(|cf| cf.as_dict())
                .and_then(|cf_dict| cf_dict.get(filter_name))
                .and_then(|filter_obj| filter_obj.as_dict())
                .and_then(|filter_dict| filter_dict.get("CFM"))
                .and_then(|cfm| cfm.as_name())
                .map(|s| s.to_string())
        };
        let stream_crypt_method = crypt_method_of("StmF");
        let string_crypt_method = crypt_method_of("StrF");
        let embedded_file_crypt_method = crypt_method_of("EFF");

        // §7.6.5: on a crypt-filter document /StmF and /StrF name the filters
        // for streams and strings, and both default to /Identity — "the
        // application shall not decrypt data". A file that encrypts only its
        // embedded files (/EFF) leaves both at Identity, and its content is
        // readable without a key.
        // Table 25: a crypt filter's /CFM defaults to /None, under which the
        // reader does not decrypt the data: for the Standard handler that
        // is the Identity filter's effect. Only V2 and AESV2 decrypt.
        let method_is_none = |key: &str| -> bool {
            version >= 4
                && dict
                    .get("CF")
                    .and_then(|cf| cf.as_dict())
                    .and_then(|cf| cf.get(filter_name(key)))
                    .and_then(|f| f.as_dict())
                    .is_some_and(|f| {
                        matches!(f.get("CFM").and_then(|m| m.as_name()), None | Some("None"))
                    })
        };
        let filter_is_identity = |key: &str| -> bool {
            version >= 4 && (filter_name(key) == "Identity" || method_is_none(key))
        };
        let streams_identity = filter_is_identity("StmF");
        let strings_identity = filter_is_identity("StrF");
        let embedded_files_identity = filter_is_identity("EFF");
        let crypt_filter_methods = dict
            .get("CF")
            .and_then(|cf| cf.as_dict())
            .map(|cf| {
                cf.iter()
                    .filter_map(|(name, filter)| {
                        // Table 25: /CFM defaults to /None.
                        let cfm = match filter.as_dict()?.get("CFM") {
                            Some(m) => m.as_name()?,
                            None => "None",
                        };
                        Some((name.clone(), cfm.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(EncryptDict {
            version,
            length,
            revision,
            owner_password,
            user_password,
            permissions,
            encrypt_metadata,
            owner_encryption,
            user_encryption,
            perms,
            stream_crypt_method,
            string_crypt_method,
            streams_identity,
            strings_identity,
            embedded_file_crypt_method,
            embedded_files_identity,
            crypt_filter_methods,
        })
    }

    /// Determine the encryption algorithm from V and R values.
    ///
    /// PDF Spec: Table 20 - Encryption dictionary entries
    pub fn algorithm(&self) -> Result<Algorithm> {
        self.algorithm_for(self.stream_crypt_method.as_deref())
    }

    /// The algorithm strings are encrypted with: the `/StrF` filter's method
    /// on a crypt-filter document, which may differ from the streams'.
    pub fn string_algorithm(&self) -> Result<Algorithm> {
        self.algorithm_for(self.string_crypt_method.as_deref())
    }

    /// The algorithm embedded file streams are encrypted with: the `/EFF`
    /// filter's method on a crypt-filter document.
    pub fn embedded_file_algorithm(&self) -> Result<Algorithm> {
        self.algorithm_for(self.embedded_file_crypt_method.as_deref())
    }

    fn algorithm_for(&self, crypt_method: Option<&str>) -> Result<Algorithm> {
        match (self.version, self.revision) {
            (1, 2) | (1, 3) => Ok(Algorithm::RC4_40),
            (2, 3) => Ok(Algorithm::Rc4_128),
            (4, _) => {
                // V=4 means crypt-filter-based encryption. The actual algorithm
                // is determined by /CFM in the /CF dictionary (PDF Spec Table 25):
                //   "V2" = RC4-128
                //   "AESV2" = AES-128
                match crypt_method {
                    Some("V2") => {
                        log::info!("V=4 R={}: CFM=V2 → RC4-128", self.revision);
                        Ok(Algorithm::Rc4_128)
                    },
                    Some("AESV2") | None => {
                        // None: /CF missing or unparseable — default to AES-128
                        // for backward compatibility.
                        Ok(Algorithm::Aes128)
                    },
                    // Table 25 names V2 and AESV2 for this revision (and None,
                    // which hands decryption to the security handler).
                    // Anything else is not guessed: a wrong algorithm decrypts
                    // every stream to noise, and the failure surfaces far from
                    // its cause.
                    Some(other) => Err(Error::Unsupported(format!(
                        "V=4 R={}: crypt filter method /{other} is not one ISO 32000-1 \
                         Table 25 defines for the standard security handler",
                        self.revision
                    ))),
                }
            },
            (5, 5) | (5, 6) => Ok(Algorithm::Aes256),
            // Lenient: V determines algorithm, R may be non-standard
            (1, r) => {
                log::warn!("Non-standard encryption V=1, R={}, using RC4-40", r);
                Ok(Algorithm::RC4_40)
            },
            (2, r) => {
                log::warn!("Non-standard encryption V=2, R={}, using RC4-128", r);
                Ok(Algorithm::Rc4_128)
            },
            _ => Err(Error::Unsupported(format!(
                "Unsupported encryption version V={}, R={}",
                self.version, self.revision
            ))),
        }
    }

    /// Get the effective key length in bytes.
    pub fn key_length_bytes(&self) -> usize {
        if let Some(length) = self.length {
            (length / 8) as usize
        } else {
            // Default key lengths based on version. Table 20: /Length
            // (versions 2 and 3) defaults to 40 bits.
            match self.version {
                1..=3 => 5, // 40 bits
                4 => 16,    // 128 bits (AES-128)
                5 => 32,    // 256 bits (AES-256)
                _ => 16,    // Default to 128 bits
            }
        }
    }
}

#[cfg(test)]
#[path = "_tests/mod__tests.rs"]
mod tests;
