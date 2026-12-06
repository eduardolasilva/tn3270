use tn3270_core::address;
use tn3270_core::consts::{aid, color, commands, ext_attr, orders, wcc};
use tn3270_core::datastream::DataStreamProcessor;
use tn3270_core::ebcdic::{self, CodePage};
use tn3270_core::screen::{fa, KeyboardLock, ScreenBuffer, ScreenModel};
use tn3270_core::tracer;

fn new(model: ScreenModel) -> (ScreenBuffer, DataStreamProcessor) {
    (ScreenBuffer::new(model, CodePage::Cp037), DataStreamProcessor::new(true))
}

fn e(s: &str) -> Vec<u8> {
    ebcdic::encode(s, CodePage::Cp037)
}

fn sba(a: usize, size: usize) -> Vec<u8> {
    let (b1, b2) = address::encode(a, size);
    vec![orders::SET_BUFFER_ADDRESS, b1, b2]
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn login_screen() -> Vec<u8> {
    cat(&[
        &[commands::ERASE_WRITE, wcc::KEYBOARD_RESTORE | wcc::RESET_MDT],
        &sba(0, 1920),
        &[orders::START_FIELD, 0x60],
        &e("USER:"),
        &[orders::START_FIELD, 0x40, orders::INSERT_CURSOR],
        &sba(30, 1920),
        &[orders::START_FIELD, 0x60],
    ])
}

#[test]
fn erase_write_builds_fields_and_cursor() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    s.keyboard_lock = KeyboardLock::SystemWait;
    d.process_record(&mut s, &login_screen());
    assert!(s.is_fa(0) && fa::is_protected(s.cell(0).attr));
    assert_eq!(s.display_char(1), 'U');
    assert!(s.is_fa(6));
    assert_eq!(s.cursor(), 7);
    assert_eq!(s.keyboard_lock, KeyboardLock::Unlocked);
}

#[test]
fn write_without_restore_keeps_lock_and_starts_at_cursor() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    s.keyboard_lock = KeyboardLock::SystemWait;
    s.set_cursor_address(100);
    d.process_record(&mut s, &cat(&[&[commands::WRITE, 0x00], &e("X")]));
    assert_eq!(s.keyboard_lock, KeyboardLock::SystemWait);
    assert_eq!(s.display_char(100), 'X');
}

#[test]
fn sna_command_codes() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &cat(&[&[0x05, 0x02], &e("ABC")]));
    assert_eq!(s.display_char(0), 'A');
}

#[test]
fn ewa_switches_size_and_ew_back() {
    let (mut s, mut d) = new(ScreenModel::Model5);
    assert_eq!((s.rows(), s.cols()), (24, 80));
    d.process_record(&mut s, &[commands::ERASE_WRITE_ALTERNATE, 0x02]);
    assert_eq!((s.rows(), s.cols()), (27, 132));
    d.process_record(&mut s, &[commands::ERASE_WRITE, 0x02]);
    assert_eq!((s.rows(), s.cols()), (24, 80));
}

#[test]
fn read_modified_unformatted_sends_typed_text() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &[commands::ERASE_WRITE, 0x02]);
    for c in "LOGON TSO".chars() {
        s.type_character(c);
    }
    let (c1, c2) = address::encode(9, 1920);
    assert_eq!(d.build_read_modified(&s, aid::ENTER, false, false), cat(&[&[aid::ENTER, c1, c2], &e("LOGON TSO")]));
}

#[test]
fn read_modified_preserves_spaces() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &login_screen());
    for c in "JOHN SMITH".chars() {
        s.type_character(c);
    }
    let (c1, c2) = address::encode(s.cursor(), 1920);
    assert_eq!(d.build_read_modified(&s, aid::ENTER, false, false), cat(&[&[aid::ENTER, c1, c2], &sba(7, 1920), &e("JOHN SMITH")]));
}

#[test]
fn short_reads() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &login_screen());
    s.type_character('X');
    assert_eq!(d.build_read_modified(&s, aid::PA1, false, false), vec![aid::PA1]);
    assert_eq!(d.build_read_modified(&s, aid::CLEAR, false, false), vec![aid::CLEAR]);
}

#[test]
fn repeat_to_address() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &cat(&[&[commands::ERASE_WRITE, 0x02, orders::REPEAT_TO_ADDRESS, 0x40, 0x40], &e("*")]));
    assert!((0..s.size()).all(|a| s.display_char(a) == '*'));
    let (b1, b2) = address::encode(80, 1920);
    d.process_record(&mut s, &cat(&[&[commands::ERASE_WRITE, 0x02, orders::REPEAT_TO_ADDRESS, b1, b2], &e("-")]));
    assert_eq!(s.display_char(79), '-');
    assert_eq!(s.display_char(80), ' ');
}

#[test]
fn program_tab_after_text_null_fills() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(
        &mut s,
        &cat(&[
            &[commands::ERASE_WRITE, 0x02, orders::START_FIELD, 0x40],
            &e("OLDVALUE"),
            &sba(20, 1920),
            &[orders::START_FIELD, 0x40],
            &sba(40, 1920),
            &[orders::START_FIELD, 0x60],
        ]),
    );
    d.process_record(&mut s, &cat(&[&[commands::WRITE, 0x02], &sba(1, 1920), &e("AB"), &[orders::PROGRAM_TAB], &e("Z")]));
    assert_eq!(s.display_char(1), 'A');
    assert_eq!(s.cell(3).data, 0);
    assert_eq!(s.display_char(21), 'Z');
}

#[test]
fn orders_are_not_rendered_and_colors_apply() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(
        &mut s,
        &cat(&[
            &[
                commands::ERASE_WRITE,
                0x02,
                orders::START_FIELD_EXTENDED,
                2,
                ext_attr::FIELD_ATTRIBUTE,
                0x60,
                ext_attr::FOREGROUND,
                color::YELLOW,
            ],
            &[orders::SET_ATTRIBUTE, ext_attr::FOREGROUND, color::PINK],
            &e("HI"),
        ]),
    );
    let snap = s.snapshot();
    assert_eq!(snap.cells[1].color, color::PINK);
    assert_eq!(snap.row_text(0).trim(), "HI");
}

#[test]
fn base_colors_3279() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(
        &mut s,
        &cat(&[
            &[commands::ERASE_WRITE, 0x02, orders::START_FIELD, 0x60],
            &e("P"),
            &[orders::START_FIELD, 0x68],
            &e("I"),
            &[orders::START_FIELD, 0x40],
            &e("U"),
            &[orders::START_FIELD, 0x48],
            &e("R"),
        ]),
    );
    let snap = s.snapshot();
    assert_eq!(
        [snap.cells[1].color, snap.cells[3].color, snap.cells[5].color, snap.cells[7].color],
        [color::BLUE, color::WHITE, color::GREEN, color::RED]
    );
}

#[test]
fn hidden_field_not_dumped() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(&mut s, &cat(&[&[commands::ERASE_WRITE, 0x02, orders::START_FIELD, 0x4C], &e("SECRET")]));
    assert!(!s.dump_text().contains("SECRET"));
}

#[test]
fn query_reply_well_formed() {
    let (mut s, mut d) = new(ScreenModel::Model4);
    let reply = d.process_record(&mut s, &[commands::WRITE_STRUCTURED_FIELD, 0x00, 0x05, 0x01, 0xFF, 0x02]).unwrap();
    assert_eq!(reply[0], aid::STRUCTURED_FIELD);
    let mut codes = Vec::new();
    let mut i = 1;
    while i < reply.len() {
        let len = ((reply[i] as usize) << 8) | reply[i + 1] as usize;
        assert!(len >= 4 && i + len <= reply.len());
        assert_eq!(reply[i + 2], 0x81);
        codes.push(reply[i + 3]);
        if reply[i + 3] == 0x81 {
            assert_eq!(((reply[i + 6] as usize) << 8) | reply[i + 7] as usize, 80);
            assert_eq!(((reply[i + 8] as usize) << 8) | reply[i + 9] as usize, 43);
        }
        i += len;
    }
    assert_eq!(codes, vec![0x80, 0x81, 0x86, 0x87, 0x88, 0x95, 0xA6]);
    assert!(d.queried, "Query marks the session as DFT-capable");
}

#[test]
fn wsf_outbound_3270ds_and_read_buffer() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    let body = cat(&[&[0x40, 0x00, commands::ERASE_WRITE, 0x02, orders::START_FIELD, 0x60], &e("A")]);
    let len = body.len() + 2;
    d.process_record(&mut s, &cat(&[&[commands::WRITE_STRUCTURED_FIELD, (len >> 8) as u8, len as u8], &body]));
    let rb = d.process_record(&mut s, &[commands::READ_BUFFER]).unwrap();
    assert_eq!(rb[0], aid::NO_AID);
    assert_eq!(rb[3], orders::START_FIELD);
    assert_eq!(rb[5], ebcdic::from_unicode('A', CodePage::Cp037).unwrap());
    assert_eq!(rb.len(), 3 + 2 + (s.size() - 1));
}

// ---- diagnóstico / tolerância (caso real Hercules + ISPF) ----

#[test]
fn model2_host_using_32_rows_grows_and_keeps_command_line() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    let (r1, r2) = address::encode(2001, 2560);
    let command = 3 * 80 + 12;
    d.process_record(
        &mut s,
        &cat(&[
            &[commands::ERASE_WRITE, wcc::KEYBOARD_RESTORE],
            &sba(1920, 2560),
            &[orders::REPEAT_TO_ADDRESS, r1, r2, 0x60],
            &sba(command, 2560),
            &[orders::START_FIELD, 0x40, orders::INSERT_CURSOR],
        ]),
    );
    assert_eq!((s.rows(), s.cols()), (32, 80));
    assert_eq!(s.cursor(), command + 1);
    assert!(!s.is_keyboard_locked());
    assert!(d.warnings[0].contains("enlarged to 32x80"));
}

#[test]
fn model4_promotes_to_alternate() {
    let (mut s, mut d) = new(ScreenModel::Model4);
    let bottom = 41 * 80;
    d.process_record(&mut s, &cat(&[&[commands::ERASE_WRITE, wcc::KEYBOARD_RESTORE], &sba(bottom, 3440), &e("F1=Help")]));
    assert_eq!((s.rows(), s.cols()), (43, 80));
    assert_eq!(s.display_char(bottom), 'F');
    assert_eq!(d.warnings.len(), 1);
}

#[test]
fn invalid_address_skips_only_until_next_valid_sba() {
    let (mut s, mut d) = new(ScreenModel::Model2);
    d.process_record(
        &mut s,
        &cat(&[
            &[commands::ERASE_WRITE, 0x02, orders::SET_BUFFER_ADDRESS, 0x3F, 0xFF],
            &e("LOST"),
            &sba(100, 1920),
            &e("KEPT"),
            &[orders::INSERT_CURSOR],
        ]),
    );
    assert_eq!(s.display_char(100), 'K');
    assert_eq!(s.cursor(), 104);
    assert!(!s.dump_text().contains("LOST"));
    assert!(d.warnings[0].contains("Invalid buffer address"));
}

#[test]
fn masked_read_modified_hides_passwords() {
    let (mut s, d) = new(ScreenModel::Model2);
    s.set_field_attribute(0, 0x4C, 0, 0);
    s.set_field_attribute(9, 0x60, 0, 0);
    s.set_cursor_address(1);
    for c in "SECRET".chars() {
        s.type_character(c);
    }
    let real = ebcdic::decode(&d.build_read_modified(&s, aid::ENTER, false, false), CodePage::Cp037);
    let masked = ebcdic::decode(&d.build_read_modified(&s, aid::ENTER, false, true), CodePage::Cp037);
    assert!(real.contains("SECRET"));
    assert!(masked.contains("******") && !masked.contains("SECRET"));
}

#[test]
fn tracer_describes_orders() {
    let rec = cat(&[
        &[commands::ERASE_WRITE, 0xC3],
        &sba(240, 1920),
        &[orders::START_FIELD, 0x60],
        &e("Option ===>"),
        &[orders::START_FIELD_EXTENDED, 2, 0xC0, 0x40, 0x41, 0xF4, orders::INSERT_CURSOR],
    ]);
    let t = tracer::describe_host_to_terminal(&rec, 80, CodePage::Cp037);
    assert!(t.contains("ERASE/WRITE") && t.contains("SBA(4,1)") && t.contains("'Option ===>'") && t.contains("IC"));
}
