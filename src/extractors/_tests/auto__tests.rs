use super::*;

#[test]
fn extract_mode_default_is_auto() {
    // README locked decision 2.
    assert_eq!(ExtractMode::default(), ExtractMode::Auto);
    assert_eq!(AutoExtractOptions::default().mode, ExtractMode::Auto);
}

// ── classifier (pure, injected primitives — no PdfDocument) ──

fn sig() -> PageSignals {
    PageSignals {
        text_glyph_count: 0,
        text_area_ratio: 0.0,
        image_area_ratio: 0.0,
        codec: ImageCodecClass::None,
        invisible_text_ratio: 0.0,
        garbled_ratio: 0.0,
        fragmented_word_ratio: 0.0,
        consecutive_repeat_ratio: 0.0,
        vector_path_density: 0.0,
        vector_path_count: 0,
        has_reliable_structure: false,
        producer_prior: ProducerPrior::Unknown,
        page_is_empty: false,
    }
}

/// A page with no glyphs is classified by its images, paths and
/// structure alone: its text's render modes, garbling, fragmented and
/// repeated words change nothing, so a reader that need not gather them
/// may leave them at zero. Nor is such a page ever a text layer, the one
/// kind the text-quality gate can override.
#[test]
fn test_a_page_without_glyphs_is_classified_alike_whatever_its_text_signals() {
    let mut seed = 0x51a7_e5c0_9d3b_11f7u64;
    let mut next = move |m: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % m
    };
    let unit = |v: u64| v as f32 / 1000.0;
    let opts = AutoExtractOptions::balanced();
    let codecs = [
        ImageCodecClass::None,
        ImageCodecClass::Ccitt,
        ImageCodecClass::Jbig2,
        ImageCodecClass::Dct,
        ImageCodecClass::Other,
    ];
    let priors = [
        ProducerPrior::Scanner,
        ProducerPrior::Authoring,
        ProducerPrior::Unknown,
    ];
    let mut kinds = std::collections::HashSet::new();
    for _ in 0..20_000 {
        let mut s = sig();
        s.image_area_ratio = if next(4) == 0 { 0.0 } else { unit(next(1001)) };
        s.codec = codecs[next(5) as usize];
        s.vector_path_count = [0, 1, 10, 23, 24, 25, 400][next(7) as usize];
        s.vector_path_density = unit(next(1001));
        s.has_reliable_structure = next(2) == 0;
        s.producer_prior = priors[next(3) as usize];
        s.page_is_empty = next(3) == 0;
        // No glyph covers any of the page.
        s.text_area_ratio = 0.0;
        let neutral = s;
        s.invisible_text_ratio = unit(next(1001));
        s.garbled_ratio = unit(next(1001));
        s.fragmented_word_ratio = unit(next(1001));
        s.consecutive_repeat_ratio = unit(next(1001));
        let (kind, _, _) = classify_from_signals(&s, &opts);
        let (neutral_kind, _, _) = classify_from_signals(&neutral, &opts);
        assert_eq!(kind, neutral_kind, "{s:?}");
        assert_ne!(kind, PageKind::TextLayer, "{s:?}");
        kinds.insert(format!("{kind:?}"));
    }
    assert!(kinds.len() >= 2, "kinds reached: {kinds:?}");
}

/// Text of `n` letters, in words of five.
fn words(n: usize) -> String {
    "abcde ".repeat(n / 5)
}

#[test]
fn test_codes_that_map_to_words_of_punctuation_leave_the_text_to_be_judged() {
    // A standard encoding laid over another script's glyphs: every code
    // maps, to marks and symbols.
    let soup = ". *( )+( ,-( ! ! \"# $%& '() y/3 = 9 / : ( / ^ .(:& #$ ! & , / ( ! 1L";
    assert_eq!(mapping_evidence(counts(0, 0), soup), MappingEvidence::Unknown);
    // Dot leaders repeat one word, counted once: a contents page stays mapped.
    let contents = "Contents 1 Introduction . . . . . . . . . . 1 2 Methods . . . . . . . 3";
    assert_eq!(mapping_evidence(counts(0, 0), contents), MappingEvidence::Mapped);
}

fn counts(unmapped: u32, guessed: u32) -> Option<crate::extractors::text::CodeMapping> {
    Some(crate::extractors::text::CodeMapping { unmapped, guessed })
}

#[test]
fn test_codes_that_all_mapped_are_mapped_evidence() {
    assert_eq!(mapping_evidence(counts(0, 0), &words(200)), MappingEvidence::Mapped);
    // A few codes without a value among many mapped ones stay mapped.
    assert_eq!(mapping_evidence(counts(3, 0), &words(200)), MappingEvidence::Mapped);
}

#[test]
fn test_unmapped_codes_past_the_limit_make_the_layer_unusable() {
    // 120 codes dropped as unmapped beside 30 shown: 80% have no value.
    assert_eq!(mapping_evidence(counts(120, 0), &words(30)), MappingEvidence::Unmapped(0.8));
    assert_eq!(
        text_quality_gate_with("readable looking text here", MappingEvidence::Unmapped(0.8)),
        Some(ReasonCode::GlyphMappingMissing)
    );
}

#[test]
fn test_a_kept_replacement_character_is_not_counted_as_shown() {
    // 20 mapped letters and 6 unmapped codes kept as U+FFFD: 6 of 26
    // codes have no value, past a fifth, whether or not they are kept.
    let kept = format!("{} {}", "abcde ".repeat(4), "\u{FFFD}".repeat(6));
    let dropped = "abcde ".repeat(4);
    assert_eq!(mapping_evidence(counts(6, 0), &kept), mapping_evidence(counts(6, 0), &dropped));
    assert!(matches!(mapping_evidence(counts(6, 0), &dropped), MappingEvidence::Unmapped(_)));
}

#[test]
fn test_guessed_codes_or_no_counts_leave_the_text_to_be_judged() {
    assert_eq!(mapping_evidence(counts(0, 5), &words(200)), MappingEvidence::Unknown);
    assert_eq!(mapping_evidence(None, &words(200)), MappingEvidence::Unknown);
    assert_eq!(mapping_evidence(counts(0, 0), ""), MappingEvidence::Unknown);
    let frag = "a b c d e f g h i j k l m n o p q r s t";
    assert_eq!(
        text_quality_gate_with(frag, MappingEvidence::Unknown),
        text_quality_gate(frag),
        "with no evidence the text gate decides"
    );
}

#[test]
fn test_mapped_short_tokens_pass_but_mapped_replacement_text_does_not() {
    let short = "a an to be is it of on at by in up so no we he me us do go";
    assert!(text_quality_gate(short).is_some(), "the text gate alone flags it");
    assert_eq!(text_quality_gate_with(short, MappingEvidence::Mapped), None);
    let tofu: String = "\u{E000}".repeat(40);
    assert_eq!(
        text_quality_gate_with(&tofu, MappingEvidence::Mapped),
        Some(ReasonCode::GlyphMappingMissing),
        "codes mapped to private-use characters are still unusable"
    );
}

#[test]
fn test_mapped_punctuation_soup_is_unusable_but_a_dotted_contents_page_is_not() {
    let soup = ",- ./+.( ,/.0, .'.( 1.$.$$#.$.'!.$..& ?@''/ ?/&'3 ?&'@ ,-( ! ! \"# $%&";
    assert_eq!(
        text_quality_gate_with(soup, MappingEvidence::Mapped),
        Some(ReasonCode::TextLayerBelowThreshold)
    );
    let contents = "Contents 1 Introduction . . . . . . . . . . . . . . . . . . . 1 \
                        2 Methods . . . . . . . . . . . . . . . . . . . . . . . 3 \
                        3 Results ...................................... 7";
    assert_eq!(text_quality_gate_with(contents, MappingEvidence::Mapped), None);
    // Letters of any script count as letters.
    let other_script = "Перв. примен. Справ. № Подп. и дата Взам. инв. № Инв. № дубл.";
    assert_eq!(text_quality_gate_with(other_script, MappingEvidence::Mapped), None);
}

#[test]
fn quality_gate_flags_cid_garbage_and_passes_clean() {
    let garbage: String = "\u{FFFD}".repeat(40);
    assert_eq!(text_quality_gate(&garbage), Some(ReasonCode::GlyphMappingMissing));
    assert_eq!(
        text_quality_gate("The quick brown fox jumps over the lazy dog repeatedly."),
        None
    );
}

#[test]
fn quality_gate_catches_column_scramble_and_fragmentation() {
    // Critical fragmentation hard-trigger (every glyph split).
    let frag = "a b c d e f g h i j k l m n o p q r s t";
    assert_eq!(text_quality_gate(frag), Some(ReasonCode::GlyphMappingMissing));
    // Consecutive-repeat / 2-column scramble.
    let scramble = "alpha alpha beta beta gamma gamma delta delta epsilon epsilon zeta zeta";
    assert_eq!(text_quality_gate(scramble), Some(ReasonCode::TextLayerBelowThreshold));
}

#[test]
fn quality_gate_does_not_flag_dense_cjk_prose_as_fragmented() {
    // Real Japanese sentence about cats (no inter-word spaces — this
    // script never has them). Naturally clusters into short 1-3
    // character "words" once split at whatever boundary a caller
    // uses; that must not read as glyph-per-span CMap breakage the
    // way it legitimately would for Latin text.
    let ja = "ネコ 猫 は 狭義 に は 食肉目 ネコ科 ネコ属 に 分類 される \
                  リビア ヤマネコ が 家畜 化 された イエネコ に 対する 通称 である";
    assert_eq!(
        text_quality_gate(ja),
        None,
        "dense CJK prose must not trigger the text-quality gate"
    );
    assert!(is_cjk_dominant_text(ja));
    assert!(!is_cjk_dominant_text("The quick brown fox jumps over the lazy dog."));
}

#[test]
fn cascade_empty_scanned_sparse_over_scan_hybrid_textlayer() {
    // Empty.
    let mut s = sig();
    s.page_is_empty = true;
    assert_eq!(classify_from_signals(&s, &AutoExtractOptions::balanced()).0, PageKind::Empty);

    // Pure scan (CCITT) → high-confidence Scanned.
    let mut s = sig();
    s.image_area_ratio = 0.97;
    s.codec = ImageCodecClass::Ccitt;
    let (k, c, _) = classify_from_signals(&s, &AutoExtractOptions::balanced());
    assert_eq!(k, PageKind::Scanned);
    assert!(c >= 0.95);

    // Sparse text over a scan (case G — the headline fix): a tiny
    // header must NOT classify as TextLayer. Its clean, visible glyphs
    // are kept alongside the OCR of the scan: Mixed.
    let mut s = sig();
    s.image_area_ratio = 0.95;
    s.text_glyph_count = 60; // a Bates/header line
    s.text_area_ratio = 0.02; // but covers ~nothing
    assert_eq!(classify_from_signals(&s, &AutoExtractOptions::balanced()).0, PageKind::Mixed);

    // Hybrid: real text + sub-page image (cases D/S).
    let mut s = sig();
    s.text_glyph_count = 800;
    s.text_area_ratio = 0.5;
    s.image_area_ratio = 0.25;
    assert_eq!(
        classify_from_signals(&s, &AutoExtractOptions::balanced()).0,
        PageKind::ImageText
    );

    // Clean born-digital → TextLayer; structure boosts confidence.
    let mut s = sig();
    s.text_glyph_count = 1200;
    s.text_area_ratio = 0.6;
    s.has_reliable_structure = true;
    let (k, c, r) = classify_from_signals(&s, &AutoExtractOptions::balanced());
    assert_eq!(k, PageKind::TextLayer);
    assert_eq!(r, ReasonCode::NativeTextHighConfidence);
    assert!(c >= 0.90);
}

/// A scan with a vector stamp ("PAID") is mixed: the stamp's glyphs are
/// kept and merged with the OCR of the raster. Mixed was never returned,
/// so the stamp was dropped for OCR alone. An invisible OCR layer, or
/// garbled glyphs, do not make a page mixed.
#[test]
fn test_a_scan_with_visible_native_glyphs_is_mixed() {
    let mut s = sig();
    s.image_area_ratio = 0.97;
    s.text_glyph_count = 4; // "PAID"
    s.text_area_ratio = 0.01;
    let (kind, _, reason) = classify_from_signals(&s, &AutoExtractOptions::balanced());
    assert_eq!(kind, PageKind::Mixed);
    assert_eq!(reason, ReasonCode::TextLayerBelowThreshold);

    let mut invisible = s;
    invisible.invisible_text_ratio = 1.0;
    assert_eq!(
        classify_from_signals(&invisible, &AutoExtractOptions::balanced()).0,
        PageKind::Scanned
    );
    let mut garbled = s;
    garbled.garbled_ratio = 0.9;
    assert_eq!(
        classify_from_signals(&garbled, &AutoExtractOptions::balanced()).0,
        PageKind::Scanned
    );
}

#[test]
fn cascade_keeps_good_ocr_sidecar_over_scan() {
    // Case C/C2: scan + usable invisible OCR text → keep the text.
    let mut s = sig();
    s.image_area_ratio = 0.96;
    s.text_glyph_count = 1500;
    s.text_area_ratio = 0.55;
    s.invisible_text_ratio = 0.95;
    assert_eq!(
        classify_from_signals(&s, &AutoExtractOptions::balanced()).0,
        PageKind::TextLayer
    );
}
