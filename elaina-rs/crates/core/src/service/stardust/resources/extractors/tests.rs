use super::*;
use crate::domain::stardust::resources::{MAX_IMAGE_BYTES, ResourceKind};
use ::image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
};
use lopdf::{
    Document, Object, Stream,
    content::{Content, Operation},
    dictionary,
};
use std::io::Write;

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32fast::hash(&out[start..]).to_be_bytes());
}

/// Small valid ZIP builder also permits intentionally duplicate/corrupt records
/// that a friendly ZipWriter would refuse to construct.
fn zip_members(members: &[(&str, Vec<u8>, bool, Option<u32>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut records = Vec::new();
    for (name, bytes, deflate, declared) in members {
        let offset = out.len() as u32;
        let data = if *deflate {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        } else {
            bytes.clone()
        };
        let method = if *deflate { 8u16 } else { 0 };
        let crc = crc32fast::hash(bytes);
        let size = declared.unwrap_or(bytes.len() as u32);
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&data);
        records.push((name, method, crc, data.len() as u32, size, offset));
    }
    let central = out.len() as u32;
    for (name, method, crc, compressed, size, offset) in records {
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&compressed.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0; 12]);
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    let central_len = out.len() as u32 - central;
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_len.to_le_bytes());
    out.extend_from_slice(&central.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
fn docx_parts(document: &str) -> Vec<(&'static str, Vec<u8>, bool, Option<u32>)> {
    vec![
        ("[Content_Types].xml",br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec(),true,None),
        ("_rels/.rels",br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_vec(),true,None),
        ("word/document.xml",document.as_bytes().to_vec(),true,None),
    ]
}
fn word(body: &str) -> String {
    format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    )
}
fn pdf_document(page_texts: &[Option<&str>], cmap: Option<&str>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = if let Some(cmap) = cmap {
        let cmap = doc.add_object(Stream::new(dictionary! {}, cmap.as_bytes().to_vec()));
        doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type0","BaseFont"=>"Test","Encoding"=>"Identity-H","ToUnicode"=>cmap})
    } else {
        doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"})
    };
    let resources = doc.add_object(dictionary! {"Font"=>dictionary!{"F1"=>font}});
    let mut pages: Vec<Object> = Vec::new();
    for text in page_texts {
        let operations = if let Some(text) = text {
            vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec![Object::Name(b"F1".to_vec()), 12.into()]),
                Operation::new("Tj", vec![Object::string_literal(*text)]),
                Operation::new("T*", vec![]),
                Operation::new("Tj", vec![Object::string_literal("second line")]),
                Operation::new("ET", vec![]),
            ]
        } else {
            vec![]
        };
        let bytes = Content { operations }.encode().unwrap();
        let content = doc.add_object(Stream::new(dictionary! {}, bytes));
        pages.push(doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages_id,"Contents"=>content,"Resources"=>resources,"MediaBox"=>vec![0.into(),0.into(),600.into(),800.into()]}).into());
    }
    doc.objects.insert(
        pages_id,
        dictionary! {"Type"=>"Pages","Kids"=>pages,"Count"=>page_texts.len() as i64}.into(),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages_id});
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn strict_text_boms_markdown_and_mime_check() {
    let text = "# 标题\nfirst\tsecond";
    let utf8 = [vec![0xef, 0xbb, 0xbf], text.as_bytes().to_vec()].concat();
    for bytes in [
        utf8,
        [
            vec![0xff, 0xfe],
            text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        ]
        .concat(),
        [
            vec![0xfe, 0xff],
            text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        ]
        .concat(),
    ] {
        let value = extract_file(&bytes, Some("text/markdown; charset=utf-8")).unwrap();
        assert_eq!(value.text, text);
        assert_eq!(value.mime_type, "text/markdown");
        assert_eq!(value.pages[0].page, None);
    }
    for invalid in [
        vec![0xff, 0xfe, 0],
        vec![0xff, 0xfe, 0, 0xd8],
        vec![0xff, 0],
        vec![b'a', 0, b'b'],
    ] {
        assert!(extract_file(&invalid, None).is_err());
    }
    assert!(
        extract_file(b"ordinary text", Some("application/pdf"))
            .unwrap_err()
            .to_string()
            .contains("mime_mismatch")
    );
    assert!(
        extract_file(b" \n", None)
            .unwrap_err()
            .to_string()
            .contains("no_text")
    );
}

#[test]
fn file_text_and_image_bytes_are_bounded_before_decode() {
    assert!(
        extract_file(&vec![b'x'; MAX_DOCUMENT_BYTES + 1], None)
            .unwrap_err()
            .to_string()
            .contains("limit_exceeded")
    );
    assert!(extract_file(&vec![b'x'; MAX_TEXT_BYTES + 1], None).is_err());
    let mut fake = vec![0; MAX_IMAGE_BYTES + 1];
    fake[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    assert!(
        extract_file(&fake, None)
            .unwrap_err()
            .to_string()
            .contains("image exceeds")
    );
}

#[test]
fn actual_png_jpeg_webp_decode_and_reject_truncation_or_wrong_mime() {
    let pixels = [255, 0, 0, 0, 255, 0];
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&pixels, 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .encode(&pixels, 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    let mut webp = Vec::new();
    WebPEncoder::new_lossless(&mut webp)
        .encode(&pixels, 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    for (bytes, mime) in [
        (png, "image/png"),
        (jpeg, "image/jpeg"),
        (webp, "image/webp"),
    ] {
        let result = extract_file(&bytes, Some(mime)).unwrap();
        assert_eq!(result.kind, ResourceKind::Image);
        assert_eq!(result.mime_type, mime);
        assert_eq!(result.image.unwrap().width, 2);
        assert!(result.text.is_empty());
        assert!(result.pages.is_empty());
        assert!(extract_file(&bytes[..bytes.len() / 2], None).is_err());
        assert!(extract_file(&bytes, Some("text/plain")).is_err());
    }
}

#[test]
fn image_dimension_crc_and_animation_rejections_are_explicit() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&9000u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut png, b"IHDR", &ihdr);
    png_chunk(&mut png, b"IEND", &[]);
    assert!(extract_file(&png, None).is_err());
    let mut animated = b"\x89PNG\r\n\x1a\n".to_vec();
    png_chunk(&mut animated, b"acTL", &[0; 8]);
    assert!(
        extract_file(&animated, None)
            .unwrap_err()
            .to_string()
            .contains("animation_unsupported")
    );
    let mut valid = Vec::new();
    PngEncoder::new(&mut valid)
        .write_image(&[1, 2, 3], 1, 1, ExtendedColorType::Rgb8)
        .unwrap();
    valid[29] ^= 1;
    assert!(
        extract_file(&valid, None)
            .unwrap_err()
            .to_string()
            .contains("CRC")
    );
}

#[test]
fn docx_paragraphs_unicode_entities_tabs_breaks_and_deleted_text() {
    let document = word(
        "<w:p><w:r><w:t>你好 &amp; &#x41;</w:t><w:tab/><w:t>tail</w:t><w:br/><w:t>next</w:t></w:r><w:del><w:r><w:t>deleted</w:t></w:r></w:del><w:r><w:instrText>hidden instruction</w:instrText></w:r></w:p><w:p><w:r><w:t>end</w:t></w:r></w:p>",
    );
    let result = extract_file(&zip_members(&docx_parts(&document)), None).unwrap();
    assert_eq!(result.text, "你好 & A\ttail\nnext\nend\n");
    assert!(!result.text.contains("hidden"));
    assert_eq!(result.pages[0].page, None);
    let mut parts = docx_parts(&document);
    parts[2].1 = [
        vec![0xff, 0xfe],
        document.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    ]
    .concat();
    assert_eq!(
        extract_file(&zip_members(&parts), None).unwrap().text,
        result.text
    );
}

#[test]
fn docx_duplicate_zip_bomb_crc_and_package_identity_are_rejected() {
    let document = word("<w:p><w:r><w:t>hello</w:t></w:r></w:p>");
    let parts = docx_parts(&document);
    let mut duplicate = parts.clone();
    duplicate.push(parts[2].clone());
    assert!(
        extract_file(&zip_members(&duplicate), None)
            .unwrap_err()
            .to_string()
            .contains("duplicate")
    );
    let mut oversized = parts.clone();
    oversized[2].3 = Some((MAX_STREAM_BYTES + 1) as u32);
    assert!(extract_file(&zip_members(&oversized), None).is_err());
    let mut bomb = parts.clone();
    bomb[2].1 = vec![b' '; MAX_STREAM_BYTES + 1];
    assert!(extract_file(&zip_members(&bomb), None).is_err());
    let mut missing = parts.clone();
    missing.remove(1);
    assert!(extract_file(&zip_members(&missing), None).is_err());
    let mut wrong_type = parts.clone();
    wrong_type[0].1 = String::from_utf8(wrong_type[0].1.clone())
        .unwrap()
        .replace("document.main+xml", "template.main+xml")
        .into_bytes();
    assert!(extract_file(&zip_members(&wrong_type), None).is_err());
    let mut external = parts.clone();
    external[1].1 = String::from_utf8(external[1].1.clone())
        .unwrap()
        .replace(
            "Target=\"word/document.xml\"",
            "Target=\"https://example.invalid/document.xml\" TargetMode=\"External\"",
        )
        .into_bytes();
    assert!(extract_file(&zip_members(&external), None).is_err());
    let mut stored = parts;
    stored[2].2 = false;
    let mut corrupt = zip_members(&stored);
    let needle = document.as_bytes();
    let start = corrupt
        .windows(needle.len())
        .position(|w| w == needle)
        .unwrap();
    corrupt[start + needle.len() - 1] ^= 1;
    assert!(
        extract_file(&corrupt, None)
            .unwrap_err()
            .to_string()
            .contains("checksum")
    );
}

#[test]
fn docx_namespace_doctype_nesting_and_empty_text_are_rejected() {
    for xml in [
        word("<w:p><w:r><w:t>&unknown;</w:t></w:r></w:p>"),
        format!(
            "<!DOCTYPE w:document [<!ENTITY x 'injected'>]>{}",
            word("<w:p><w:r><w:t>&x;</w:t></w:r></w:p>")
        ),
        word(&format!(
            "{}hello{}",
            "<w:t>".repeat(65),
            "</w:t>".repeat(65)
        )),
        word("<w:p/>").replace("wordprocessingml/2006/main", "evil.invalid/main"),
    ] {
        assert!(extract_file(&zip_members(&docx_parts(&xml)), None).is_err());
    }
    assert!(
        extract_file(&zip_members(&docx_parts(&word("<w:p/>"))), None)
            .unwrap_err()
            .to_string()
            .contains("no_text")
    );
}

#[test]
fn pdf_actual_text_preserves_page_provenance_and_line_breaks() {
    let result = extract_file(
        &pdf_document(&[Some("page-one"), Some("page-two")], None),
        Some("application/pdf"),
    )
    .unwrap();
    assert_eq!(result.pages.len(), 2);
    assert_eq!(result.pages[0].page, Some(1));
    assert_eq!(result.pages[1].page, Some(2));
    assert_eq!(result.pages[0].text, "page-one\nsecond line\n");
    assert!(result.text.contains("page-two"));
    let mut document =
        Document::load_mem(&pdf_document(&[Some("page-one"), Some("page-two")], None)).unwrap();
    let mut modern = Vec::new();
    document.save_modern(&mut modern).unwrap();
    assert!(
        modern.windows(6).any(|w| w == b"ObjStm"),
        "fixture must contain actual compressed objects"
    );
    assert_eq!(extract_file(&modern, None).unwrap().text, result.text);
}

#[test]
fn pdf_scanned_empty_malformed_and_page_limit_are_explicit() {
    assert!(
        extract_file(&pdf_document(&[None], None), None)
            .unwrap_err()
            .to_string()
            .contains("no_text")
    );
    assert!(extract_file(b"%PDF-1.7\ntruncated", None).is_err());
    assert!(
        extract_file(&pdf_document(&vec![None; 201], None), None)
            .unwrap_err()
            .to_string()
            .contains("200 pages")
    );
}

fn cmap(mapping: &str) -> String {
    format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Test def\n/CMapType 2 def\n1 begincodespacerange\n<00> <ff>\nendcodespacerange\n{mapping}\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend"
    )
}

#[test]
fn pdf_cmap_actual_mapping_and_amplification_rejections() {
    let mapping = cmap("1 beginbfchar\n<41> <4F60>\nendbfchar");
    let result = extract_file(&pdf_document(&[Some("A")], Some(&mapping)), None).unwrap();
    assert!(result.pages[0].text.starts_with('你'));
    let bomb = cmap("1 beginbfrange\n<00000000> <FFFFFFFF> <0041>\nendbfrange");
    assert!(
        extract_file(&pdf_document(&[Some("A")], Some(&bomb)), None)
            .unwrap_err()
            .to_string()
            .contains("CMap expanded")
    );
    let overflow = cmap("1 beginbfrange\n<01> <02> <0061FFFF>\nendbfrange");
    assert!(pdf::validate_test_cmap(overflow.as_bytes()).is_err());
}

#[test]
fn pdf_tounicode_is_authoritative_and_silent_encoding_fallback_is_rejected() {
    let mapping = cmap("1 beginbfchar\n<41> <4F60>\nendbfchar");
    let bytes = pdf_document(&[Some("A")], Some(&mapping));
    let mut doc = Document::load_mem(&bytes).unwrap();
    for object in doc.objects.values_mut() {
        if let Object::Dictionary(font) = object {
            if font.has_type(b"Font") {
                font.set("Subtype", "Type1");
                font.set("BaseFont", "Helvetica");
                font.set("Encoding", "WinAnsiEncoding");
            }
        }
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let result = extract_file(&bytes, None).unwrap();
    assert!(
        result.pages[0].text.starts_with('你'),
        "ToUnicode must take precedence over raw WinAnsi glyph codes"
    );
    let malformed = mapping.replace("CMapName currentdict", "UnsupportedName currentdict");
    assert!(
        pdf::validate_test_cmap(malformed.as_bytes()).is_ok(),
        "safety validation alone does not prove the library accepted the mapping"
    );
    let error = extract_file(&pdf_document(&[Some("A")], Some(&malformed)), None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("resource_pdf_encoding_unsupported")
    );
}

#[test]
fn pdf_decompression_bomb_and_object_stream_overlap_are_rejected() {
    let original = pdf_document(&[Some("hello")], None);
    let mut doc = Document::load_mem(&original).unwrap();
    let page = *doc.get_pages().values().next().unwrap();
    let id = doc
        .get_dictionary(page)
        .unwrap()
        .get(b"Contents")
        .unwrap()
        .as_reference()
        .unwrap();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&vec![b' '; MAX_STREAM_BYTES + 1])
        .unwrap();
    doc.objects.insert(
        id,
        Stream::new(
            dictionary! {"Filter"=>"FlateDecode"},
            encoder.finish().unwrap(),
        )
        .into(),
    );
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    assert!(extract_file(&bytes, None).is_err());
    let mut doc = Document::load_mem(&original).unwrap();
    doc.add_object(Stream::new(
        dictionary! {"Type"=>"Holder","N"=>2,"First"=>10},
        b"90 0 91 0 (large literal)".to_vec(),
    ));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    // save_to intentionally omits objects already marked ObjStm. Serialize a
    // neutral six-character type, then replace it without moving xref offsets,
    // so this is a real reachable malformed stream rather than a dropped fixture.
    let marker = bytes
        .windows(7)
        .position(|w| w == b"/Holder")
        .expect("serialized stream must exist");
    bytes[marker..marker + 7].copy_from_slice(b"/ObjStm");
    assert!(bytes.windows(10).any(|w| w == b"90 0 91 0 "));
    assert!(
        extract_file(&bytes, None)
            .unwrap_err()
            .to_string()
            .contains("object stream")
    );
}

#[test]
fn pdf_xref_predictors_are_checked_before_any_stream_decompression() {
    // Bad compressed bytes are deliberate: a decompressor would fail for a
    // different reason. The predictor-specific error proves this entry point
    // rejected the dictionary before invoking that decompressor.
    let prefix = b"%PDF-1.7\n";
    let dictionary=b"42 0 obj\n<< /Type /XRef /Size 2 /W [1 4 2] /Length 1 /Filter /FlateDecode /DecodeParms << /Predictor 12 /Col#75mns 8193 /Colors 4 /BitsPerComponent 16 >> >>\nstream\nx\nendstream\nendobj\n";
    let mut bytes = prefix.to_vec();
    bytes.extend_from_slice(dictionary);
    bytes.extend_from_slice(format!("startxref\n{}\n%%EOF\n", prefix.len()).as_bytes());
    assert!(
        pdf::validate_test_xrefs(&bytes)
            .unwrap_err()
            .to_string()
            .contains("predictor dimensions")
    );
    assert!(
        extract_file(&bytes, None)
            .unwrap_err()
            .to_string()
            .contains("predictor dimensions")
    );
    // Valid current writer xref streams retain compatibility with this preflight.
    pdf::validate_test_xrefs(&pdf_document(&[Some("modern xref")], None)).unwrap();
}

#[test]
fn pdf_xref_prev_chain_is_preflighted_and_oversize_directories_rejected() {
    let previous=b"%PDF-1.7\n42 0 obj\n<< /Type /XRef /Size 2 /W [1 4 2] /Length 1 /DecodeParms << /Columns 9000 >> >>\nstream\nx\nendstream\nendobj\n";
    let mut bytes = previous.to_vec();
    let current = bytes.len();
    bytes.extend_from_slice(b"xref\n0 1\n0000000000 65535 f\ntrailer\n<< /Size 2 /Prev 9 >>\n");
    bytes.extend_from_slice(format!("startxref\n{current}\n%%EOF\n").as_bytes());
    assert!(
        pdf::validate_test_xrefs(&bytes)
            .unwrap_err()
            .to_string()
            .contains("predictor dimensions")
    );
    let huge=b"%PDF-1.7\nxref\n0 1\n0000000000 65535 f\ntrailer\n<< /Size 1000000000 >>\nstartxref\n9\n%%EOF\n";
    assert!(
        pdf::validate_test_xrefs(huge)
            .unwrap_err()
            .to_string()
            .contains("xref object count")
    );
}
