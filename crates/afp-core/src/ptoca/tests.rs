use super::*;

#[test]
fn coded_font_name_helpers() {
    assert_eq!(coded_font_point_size("C0H200B0"), Some(12.0));
    assert_eq!(coded_font_point_size("C0H20000"), Some(10.0));
    assert_eq!(coded_font_point_size("X0H200B0"), None);
    assert_eq!(coded_font_substitute("C04200B0"), Some(("Courier New, monospace", FontWeight::Normal)));
    assert_eq!(substitute_font("TIMES-BOLD"), Some(("Times New Roman, serif", FontWeight::Bold)));
    assert_eq!(py_title("TIMES-ROMAN").replace('-', " "), "Times Roman");
    assert_eq!(rotation_insensitive("X1ARBF").as_deref(), Some("XARBF"));
}

#[test]
fn scale_floors_like_python() {
    assert_eq!(scale(-1, 3, 1), -1);
    assert_eq!(scale(10, 0, 5), 10);
    assert_eq!(scale(300, 300, 1440), 1440);
}

fn field(sf_id: u32, data: Vec<u8>) -> StructuredField {
    StructuredField { offset: 0, sf_id, flags: 0, sequence: 0, data }
}

/// `text` in EBCDIC cp500.
fn cp500(text: &str) -> Vec<u8> {
    text.chars().map(|c| (0..=255u8).find(|&b| crate::codepages::ebcdic(&[b]).starts_with(c)).unwrap()).collect()
}

/// A CPD: a 32-byte EBCDIC description, then the counts, then the CPGID.
fn cpd(description: &str, cpgid: u16) -> Vec<u8> {
    let mut d = cp500(description);
    d.resize(32, 0x40);
    d.extend([0, 8, 0, 0, 1, 0, 0, 0]);
    d.extend(cpgid.to_be_bytes());
    d
}

#[test]
fn code_page_codec_from_its_descriptor() {
    let fields = vec![
        // Quadient Inspire: named on the BRS, CPGID 0, encoding in the description.
        field(sf::BRS, cp500("T1GMCUSR")),
        field(sf::BCP, Vec::new()),
        field(sf::CPD, cpd("ISO-8859-1", 0)),
        field(sf::ECP, Vec::new()),
        field(sf::ERS, cp500("T1GMCUSR")),
        // A private code page: no codec.
        field(sf::BCP, cp500("T1GMCT00")),
        field(sf::CPD, cpd("Inspire Designer Default CP", 0)),
        field(sf::ECP, Vec::new()),
        // A CPGID wins over the description.
        field(sf::BCP, cp500("T1V10500")),
        field(sf::CPD, cpd("ISO-8859-1", 500)),
        field(sf::ECP, Vec::new()),
    ];
    let codecs = scan_code_page_codecs(&fields);
    assert_eq!(codecs.get("T1GMCUSR").map(|c| c.name()), Some("latin-1"));
    assert!(!codecs.contains_key("T1GMCT00"));
    assert_eq!(codecs.get("T1V10500").map(|c| c.name()), Some("cp500"));
}

/// An image in a 4939x10881 object area at (916, 566), drawn from 1056x2267 pels at 300 dpi
/// (5068x10881 page units at 1440 per inch), as Quadient Inspire writes a CIM overlay.
fn mapped(mapping: Option<u8>) -> ImageRef {
    let mut img = ImageRef::new(916, 566, 4939, 10881, "image/png", Arc::new(Vec::new()));
    map_image(&mut img, mapping, Some((5068, 10881)));
    img
}

#[test]
fn position_and_trim_keeps_the_image_size_and_trims_it_to_the_area() {
    let img = mapped(Some(0x10));
    assert_eq!((img.x, img.y, img.width, img.height), (916, 566, 5068, 10881));
    assert!(img.stretch);
    assert_eq!(img.clip, Some((916, 566, 4939, 10881)));
}

#[test]
fn position_keeps_the_image_size_untrimmed() {
    let img = mapped(Some(0x00));
    assert_eq!((img.width, img.height, img.clip), (5068, 10881, None));
}

#[test]
fn center_and_trim_centers_the_image_in_the_area() {
    let img = mapped(Some(0x30));
    assert_eq!((img.x, img.y), (916 + (4939 - 5068) / 2, 566));
    assert_eq!(img.clip, Some((916, 566, 4939, 10881)));
}

#[test]
fn scale_to_fill_stretches_the_image_over_the_area() {
    let img = mapped(Some(0x60));
    assert_eq!((img.width, img.height, img.clip), (4939, 10881, None));
    assert!(img.stretch);
}

#[test]
fn scale_to_fit_or_no_mapping_fits_the_image_in_the_area() {
    for option in [Some(0x20), None] {
        let img = mapped(option);
        assert_eq!((img.width, img.height, img.clip), (4939, 10881, None));
        assert!(!img.stretch);
    }
}

#[test]
fn mio_mapping_option() {
    // Repeating group length, then the Mapping Option triplet X'04' with Position and Trim.
    assert_eq!(parse_mio(&[0x00, 0x05, 0x03, 0x04, 0x10]), Some(0x10));
    assert_eq!(parse_mio(&[0x00, 0x02]), None);
}

#[test]
fn an_overlay_offset_moves_the_trim_area_with_the_image() {
    // The SPF Mobility logo overlay: a trimmed image at (4, 0), the overlay included at (1305, 566).
    let mut overlay = Page::with_size(11905, 16837, 1440);
    let mut logo = ImageRef::new(4, 0, 2260, 2030, "image/png", Arc::new(Vec::new()));
    map_image(&mut logo, Some(0x10), Some((2304, 2030)));
    overlay.push_image(logo);
    let mut ipo = b"O1000008".to_vec();
    ipo.extend([0x00, 0x05, 0x19, 0x00, 0x02, 0x36, 0x00, 0x00]);
    let mut page = Page::with_size(11905, 16837, 1440);
    include_overlay(&mut page, &overlay, &ipo);
    let img = &page.images[0];
    assert_eq!((img.x, img.y, img.width, img.height), (1309, 566, 2304, 2030));
    assert_eq!(img.clip, Some((1309, 566, 2260, 2030)));
}

#[test]
fn an_overlay_offset_moves_the_rotation_centres() {
    // A glyph drawn as a graphic and an image, both turned 90° about (2, 4) in an overlay
    // included at (10593, 3600): they turn about the shifted point, not the page corner.
    let mut overlay = Page::with_size(614, 456, 1440);
    let glyph = Arc::new(crate::goca::GocaGraphic { svg: "<path d=\"M0 0H1\"/>".into(), gps_w: 1, gps_h: 1 });
    overlay.push_graphic(VectorGraphic {
        x: 2,
        y: -296,
        width: 200,
        height: 400,
        graphic: glyph,
        rotate: Some((90, 2, 4)),
    });
    let mut img = ImageRef::new(2, 4, 100, 100, "image/png", Arc::new(Vec::new()));
    img.rotate = Some((90, 2, 4));
    overlay.push_image(img);
    let mut ipo = b"O1000004".to_vec();
    ipo.extend([0x00, 0x29, 0x61, 0x00, 0x0E, 0x10, 0x00, 0x00]);
    let mut page = Page::with_size(11905, 16837, 1440);
    include_overlay(&mut page, &overlay, &ipo);
    let g = &page.graphics[0];
    assert_eq!((g.x, g.y, g.rotate), (10595, 3304, Some((90, 10595, 3604))));
    assert_eq!(page.images[0].rotate, Some((90, 10595, 3604)));
}
