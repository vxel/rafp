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
