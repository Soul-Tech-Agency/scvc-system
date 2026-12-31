use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use scale_core::{
    DEFAULT_TIME_ZONE, Direction, OpenDetails, PartnerType, ReadNote, SkipReason, SourceRead,
    TicketProblem, texts,
};
use scale_source_bj::{
    MapOptions, RawDiscount, RawProduct, RawTicket, Related, is_finished, map_ticket, unreadable,
};
use std::str::FromStr;

fn dec(v: &str) -> Decimal {
    Decimal::from_str(v).unwrap()
}

fn at(day: u32, h: u32, m: u32) -> Option<chrono::NaiveDateTime> {
    NaiveDate::from_ymd_opt(2026, 10, day)?.and_hms_opt(h, m, 0)
}

fn options() -> MapOptions {
    MapOptions {
        zone: DEFAULT_TIME_ZONE,
        skip_product_ids: vec!["2".to_owned()],
        exact_weight_since: DateTime::<Utc>::MAX_UTC,
    }
}

fn exact() -> MapOptions {
    MapOptions {
        exact_weight_since: DateTime::<Utc>::MIN_UTC,
        ..options()
    }
}

fn inbound() -> RawTicket {
    RawTicket {
        id: 1,
        code: Some("T001".to_owned()),
        ticket_type: Some(0),
        gross: 48000,
        tare: 16000,
        net: 32000,
        final_total: Some(dec("32000")),
        trailer_1: None,
        trailer_2: None,
        plate: Some(" ABC1D23 ".to_owned()),
        producer_id: Some(10),
        customer_id: Some(11),
        driver_id: None,
        carrier_id: None,
        gross_at: at(13, 14, 20),
        tare_at: at(13, 14, 35),
    }
}

fn related() -> Related {
    Related {
        products: vec![RawProduct {
            product_id: 1,
            name: Some("Soja".to_owned()),
        }],
        people: HashMap::from([
            (10, Some("Produtor Teste A".to_owned())),
            (11, Some("Comprador Teste B".to_owned())),
        ]),
        discounts: vec![],
        undecodable: false,
    }
}

fn finished(read: SourceRead) -> (scale_core::ScaleTicket, Vec<ReadNote>) {
    match read {
        SourceRead::Finished { ticket, notes } => (ticket, notes),
        other => panic!("expected Finished, got {other:?}"),
    }
}

#[test]
fn inbound_maps_every_field() {
    let (t, notes) = finished(map_ticket(&inbound(), &related(), &options()));
    assert!(notes.is_empty());
    assert_eq!(t.external_id, "1");
    assert_eq!(t.scale_code, "T001");
    assert_eq!(t.direction, Direction::Inbound);
    assert_eq!((t.gross_weight_kg, t.tare_weight_kg), (48000, 16000));
    assert_eq!(
        t.first_weighing_at.to_rfc3339(),
        "2026-10-13T14:20:00-03:00"
    );
    assert_eq!(
        t.second_weighing_at.to_rfc3339(),
        "2026-10-13T14:35:00-03:00"
    );
    assert_eq!(t.tractor_plate.as_deref(), Some("ABC1D23"));
    assert!(t.trailer_plates.is_empty() && !t.third_party);
    let product = t.product.unwrap();
    assert_eq!(
        (product.external_id.as_str(), product.name.as_deref()),
        ("1", Some("Soja"))
    );
    assert_eq!(t.participants.len(), 2);
    assert_eq!(t.participants[0].partner_type, PartnerType::Producer);
    assert_eq!(t.participants[1].partner_type, PartnerType::Customer);
    assert_eq!(t.participants[1].name.as_deref(), Some("Comprador Teste B"));
}

#[test]
fn outbound_takes_tare_first_and_sends_no_discounts() {
    let mut raw = inbound();
    raw.ticket_type = Some(1);
    raw.tare_at = at(13, 14, 20);
    raw.gross_at = at(13, 14, 35);
    let mut rel = related();
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("14"),
    }];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.direction, Direction::Outbound);
    assert_eq!(
        t.first_weighing_at.to_rfc3339(),
        "2026-10-13T14:20:00-03:00"
    );
    assert!(t.discounts.is_empty() && notes.is_empty());
}

#[test]
fn unfinished_tickets_are_open() {
    for edit in [
        (|t: &mut RawTicket| t.tare = 0) as fn(&mut RawTicket),
        |t| t.gross = 0,
        |t| t.net = 0,
        |t| t.code = None,
        |t| t.code = Some("  ".to_owned()),
    ] {
        let mut raw = inbound();
        edit(&mut raw);
        assert!(matches!(
            map_ticket(&raw, &related(), &options()),
            SourceRead::Open {
                closing_since: None,
                details: Some(_),
                ..
            }
        ));
    }
}

fn open_details(read: SourceRead) -> Option<OpenDetails> {
    match read {
        SourceRead::Open { details, .. } => details,
        other => panic!("expected Open, got {other:?}"),
    }
}

#[test]
fn an_open_ticket_carries_only_what_the_scale_knows() {
    let mut raw = inbound();
    raw.tare = 0;
    raw.net = 0;
    raw.final_total = None;
    let first = DEFAULT_TIME_ZONE
        .from_local_datetime(&at(13, 14, 20).unwrap())
        .unwrap()
        .fixed_offset();
    assert_eq!(
        open_details(map_ticket(&raw, &related(), &options())),
        Some(OpenDetails {
            scale_code: Some("T001".to_owned()),
            direction: Some(Direction::Inbound),
            product_name: Some("Soja".to_owned()),
            producer_name: Some("Produtor Teste A".to_owned()),
            customer_name: Some("Comprador Teste B".to_owned()),
            tractor_plate: Some("ABC1D23".to_owned()),
            gross_weight_kg: Some(48000),
            tare_weight_kg: None,
            first_weighing_at: Some(first),
        })
    );

    raw.gross = 0;
    raw.code = Some(" ".to_owned());
    raw.ticket_type = None;
    raw.plate = None;
    raw.producer_id = None;
    raw.customer_id = None;
    let nothing_known = Related {
        products: vec![],
        ..related()
    };
    assert_eq!(
        open_details(map_ticket(&raw, &nothing_known, &options())),
        Some(OpenDetails::default())
    );
}

#[test]
fn an_open_ticket_of_an_excluded_product_never_shows_in_the_system() {
    let mut raw = inbound();
    raw.tare = 0;
    let mut rel = related();
    rel.products = vec![product(2)];
    assert_eq!(open_details(map_ticket(&raw, &rel, &options())), None);
}

fn product(id: i64) -> RawProduct {
    RawProduct {
        product_id: id,
        name: None,
    }
}

#[test]
fn product_two_is_skipped_and_skip_list_is_a_setting() {
    let mut rel = related();
    rel.products = vec![product(2)];
    assert_eq!(
        map_ticket(&inbound(), &rel, &options()),
        SourceRead::Skipped {
            external_id: "1".to_owned(),
            scale_code: Some("T001".to_owned()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".to_owned()
            },
        }
    );
    let mut other = options();
    other.skip_product_ids = vec!["7".to_owned()];
    assert!(matches!(
        map_ticket(&inbound(), &rel, &other),
        SourceRead::Finished { .. }
    ));
}

#[test]
fn several_rows_all_product_two_are_skipped() {
    let mut rel = related();
    rel.products = vec![product(2), product(2)];
    assert!(matches!(
        map_ticket(&inbound(), &rel, &options()),
        SourceRead::Skipped {
            reason: SkipReason::ExcludedProduct { .. },
            ..
        }
    ));
}

#[test]
fn product_two_plus_one_other_id_sends_it_with_a_note() {
    let mut rel = related();
    rel.products = vec![product(2), product(3), product(3)];
    let (t, notes) = finished(map_ticket(&inbound(), &rel, &options()));
    assert_eq!(t.product.unwrap().external_id, "3");
    assert_eq!(
        notes,
        vec![ReadNote::ProductIgnored {
            product_id: "2".to_owned()
        }]
    );
}

#[test]
fn repeated_product_id_counts_once_and_keeps_its_name() {
    let mut rel = related();
    rel.products = vec![
        product(1),
        RawProduct {
            product_id: 1,
            name: Some("Soja".to_owned()),
        },
    ];
    let (t, notes) = finished(map_ticket(&inbound(), &rel, &options()));
    let p = t.product.unwrap();
    assert_eq!(
        (p.external_id.as_str(), p.name.as_deref()),
        ("1", Some("Soja"))
    );
    assert!(notes.is_empty());
}

#[test]
fn more_than_one_non_excluded_product_is_invalid() {
    for products in [
        vec![product(1), product(3)],
        vec![product(2), product(1), product(3)],
    ] {
        let mut rel = related();
        rel.products = products;
        assert_eq!(
            map_ticket(&inbound(), &rel, &options()),
            SourceRead::Invalid {
                external_id: "1".to_owned(),
                scale_code: Some("T001".to_owned()),
                problem: TicketProblem::Other {
                    message: "tem mais de um produto".to_owned()
                },
            }
        );
    }
}

#[test]
fn no_product_row_sends_without_product() {
    let mut rel = related();
    rel.products = vec![];
    assert!(
        finished(map_ticket(&inbound(), &rel, &options()))
            .0
            .product
            .is_none()
    );
}

#[test]
fn undecodable_related_rows_make_the_ticket_invalid_with_a_fixed_message() {
    let mut rel = related();
    rel.undecodable = true;
    assert_eq!(
        map_ticket(&inbound(), &rel, &options()),
        SourceRead::Invalid {
            external_id: "1".to_owned(),
            scale_code: Some("T001".to_owned()),
            problem: TicketProblem::Other {
                message: "linha do banco da balança em formato inesperado".to_owned()
            },
        }
    );
}

#[test]
fn undecodable_ticket_row_is_invalid_without_data() {
    assert_eq!(
        unreadable(42),
        SourceRead::Invalid {
            external_id: "42".to_owned(),
            scale_code: None,
            problem: TicketProblem::Other {
                message: "linha do banco da balança em formato inesperado".to_owned()
            },
        }
    );
}

#[test]
fn code_is_trimmed_of_spaces_only_like_the_sql() {
    assert!(is_finished(&inbound()));
    let mut raw = inbound();
    raw.code = Some("   ".to_owned());
    assert!(!is_finished(&raw));
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Open { .. }
    ));
    raw.code = Some("\t".to_owned());
    assert!(is_finished(&raw));
    raw.code = Some("  T9 ".to_owned());
    assert_eq!(
        finished(map_ticket(&raw, &related(), &options()))
            .0
            .scale_code,
        "T9"
    );
}

#[test]
fn weights_at_the_boundary_are_finished_and_zero_is_open() {
    let mut raw = inbound();
    raw.gross = 2;
    raw.tare = 1;
    raw.net = 1;
    raw.final_total = Some(dec("1"));
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Finished { .. }
    ));
    raw.net = 0;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Open { .. }
    ));
    raw.net = -5;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Open { .. }
    ));
}

#[test]
fn null_type_is_open_when_unfinished_and_unknown_when_finished() {
    let mut raw = inbound();
    raw.ticket_type = None;
    match map_ticket(&raw, &related(), &options()) {
        SourceRead::Invalid {
            problem: TicketProblem::UnknownDirection { value },
            ..
        } => assert_eq!(value, "vazio"),
        other => panic!("{other:?}"),
    }
    raw.tare = 0;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Open { .. }
    ));
}

#[test]
fn unknown_type_and_net_mismatch_are_invalid() {
    let mut raw = inbound();
    raw.ticket_type = Some(7);
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Invalid {
            problem: TicketProblem::UnknownDirection { .. },
            ..
        }
    ));
    let mut raw = inbound();
    raw.net = 31000;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Invalid {
            problem: TicketProblem::NetMismatch {
                net_kg: 31000,
                gross_kg: 48000,
                tare_kg: 16000
            },
            ..
        }
    ));
}

#[test]
fn missing_weighing_time_is_invalid() {
    let mut raw = inbound();
    raw.tare_at = None;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Invalid {
            problem: TicketProblem::Other { .. },
            ..
        }
    ));
}

#[test]
fn people_without_row_or_name_keep_the_code_and_no_id_means_no_participant() {
    let mut raw = inbound();
    raw.producer_id = None;
    raw.customer_id = Some(99);
    let (t, _) = finished(map_ticket(&raw, &related(), &options()));
    assert_eq!(t.participants.len(), 1);
    assert_eq!(t.participants[0].external_id, "99");
    assert_eq!(t.participants[0].name, None);

    let mut rel = related();
    rel.people.insert(11, Some("  ".to_owned()));
    let (t, _) = finished(map_ticket(&inbound(), &rel, &options()));
    assert_eq!(t.participants[1].name, None);
}

#[test]
fn the_driver_and_the_carrier_go_with_the_code_and_the_name_and_never_stop_the_ticket() {
    let mut raw = inbound();
    raw.driver_id = Some(13);
    raw.carrier_id = Some(14);
    let mut rel = related();
    rel.people.insert(13, Some("José".to_owned()));
    let sent = |raw: &RawTicket, rel: &Related| -> Vec<(PartnerType, String, Option<String>)> {
        let (t, _) = finished(map_ticket(raw, rel, &options()));
        t.participants
            .into_iter()
            .skip(2)
            .map(|p| (p.partner_type, p.external_id, p.name))
            .collect()
    };
    let driver = (
        PartnerType::Driver,
        "13".to_owned(),
        Some("José".to_owned()),
    );
    assert_eq!(
        sent(&raw, &rel),
        [
            driver.clone(),
            (PartnerType::Carrier, "14".to_owned(), None)
        ],
        "a name that can't be read leaves the code"
    );
    raw.carrier_id = None;
    assert_eq!(sent(&raw, &rel), [driver]);
    raw.driver_id = None;
    assert!(sent(&raw, &rel).is_empty());
}

#[test]
fn a_control_character_in_the_driver_s_or_the_carrier_s_name_goes_as_a_space() {
    let mut raw = inbound();
    raw.driver_id = Some(13);
    raw.carrier_id = Some(14);
    let mut rel = related();
    rel.people.insert(10, Some("Produtor\tTeste A".to_owned()));
    rel.people
        .insert(13, Some("\u{0}José\tExemplo\r\n".to_owned()));
    rel.people.insert(14, Some("\u{1}\u{7f}".to_owned()));
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    let names: Vec<_> = t.participants.iter().map(|p| p.name.as_deref()).collect();
    assert_eq!(
        names,
        [
            Some("Produtor\tTeste A"),
            Some("Comprador Teste B"),
            Some("José Exemplo"),
            None
        ],
        "the producer's and the customer's go as they always did"
    );
}

#[test]
fn highest_percentage_per_discount_wins_and_kg_is_exact() {
    let mut rel = related();
    rel.discounts = vec![
        RawDiscount {
            kind: 1,
            percentage: dec("14.000"),
        },
        RawDiscount {
            kind: 1,
            percentage: dec("18.000"),
        },
        RawDiscount {
            kind: 2,
            percentage: dec("1.000"),
        },
        RawDiscount {
            kind: 2,
            percentage: dec("0.500"),
        },
    ];
    let mut raw = inbound();
    raw.final_total = Some(dec("25920"));
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert!(notes.is_empty());
    assert_eq!(t.discounts.len(), 2);
    assert_eq!(t.discounts[0].external_id, "1");
    assert_eq!(t.discounts[0].name.as_deref(), Some("Umidade"));
    assert_eq!(t.discounts[0].discount_percentage, Some(dec("18")));
    assert_eq!(t.discounts[0].weight_kg, dec("5760"));
    assert_eq!(t.discounts[1].name.as_deref(), Some("Impureza"));
    assert_eq!(t.discounts[1].weight_kg, dec("320"));
    assert_eq!(t.discounts[0].measured_value, None);
}

#[test]
fn discount_with_more_than_three_places_is_rounded_half_up_and_noted() {
    let mut raw = inbound();
    raw.gross = 47000;
    raw.net = 31000;
    raw.final_total = Some(dec("26625.9"));
    let mut rel = related();
    rel.discounts = vec![
        RawDiscount {
            kind: 1,
            percentage: dec("13.333"),
        },
        RawDiscount {
            kind: 2,
            percentage: dec("0.777"),
        },
    ];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("4133.23"));
    assert_eq!(t.discounts[1].weight_kg, dec("240.87"));
    assert!(notes.is_empty());

    // net 31001 x 13.333% = 4133.36333...: the kg is cut to 3 places and the cut is reported
    raw.net = 31001;
    raw.gross = 47001;
    raw.final_total = Some(dec("26867.63667"));
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("13.333"),
    }];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("4133.363"));
    assert_eq!(
        notes,
        vec![ReadNote::DiscountRounded {
            discount_id: "1".to_owned(),
            computed_kg: dec("4133.36333"),
            sent_kg: dec("4133.363"),
        }]
    );
}

#[test]
fn rounding_goes_half_up() {
    let mut raw = inbound();
    raw.gross = 251;
    raw.tare = 1;
    raw.net = 250;
    raw.final_total = Some(dec("250"));
    let mut rel = related();
    // 250 x 0.001% = 0.0025 kg -> 0.003
    rel.discounts = vec![discount(1, "0.001")];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("0.003"));
    assert_eq!(notes.len(), 1);
    // a percentage below half of 0.001 rounds to 0 and sends nothing
    rel.discounts = vec![discount(1, "0.0004")];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert!(t.discounts.is_empty() && notes.is_empty());
}

#[test]
fn percentage_noise_from_the_float_column_is_rounded_to_three_places_before_anything() {
    let mut noisy = related();
    noisy.discounts = vec![
        discount(1, "13.000000000000002"),
        discount(2, "0.9999999999999999"),
        discount(3, "0.0005"),
    ];
    let mut clean = related();
    clean.discounts = vec![discount(1, "13"), discount(2, "1"), discount(3, "0.001")];
    let mut raw = inbound();
    raw.final_total = Some(dec("27519.68"));
    let (t, notes) = finished(map_ticket(&raw, &noisy, &options()));
    assert_eq!(
        t.discounts
            .iter()
            .map(|d| d.discount_percentage.unwrap().to_string())
            .collect::<Vec<_>>(),
        ["13", "1", "0.001"]
    );
    assert_eq!(t.discounts[0].weight_kg, dec("4160"));
    // the same output (so the same fingerprint) as the clean percentages
    assert_eq!(
        map_ticket(&raw, &noisy, &options()),
        map_ticket(&raw, &clean, &options())
    );
    assert!(notes.is_empty());
    // a half-way percentage goes up
    let mut rel = related();
    rel.discounts = vec![discount(1, "13.3335")];
    raw.final_total = Some(dec("27733.3"));
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].discount_percentage, Some(dec("13.334")));
}

#[test]
fn a_percentage_that_rounds_to_the_limit_is_in_range() {
    let mut raw = inbound();
    raw.final_total = Some(dec("0"));
    let mut rel = related();
    rel.discounts = vec![discount(1, "100.0004")];
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("32000"));
}

#[test]
fn other_discount_ids_are_noted_not_sent() {
    let mut rel = related();
    rel.discounts = vec![
        RawDiscount {
            kind: 1,
            percentage: dec("15"),
        },
        RawDiscount {
            kind: 9,
            percentage: dec("2"),
        },
        RawDiscount {
            kind: 9,
            percentage: dec("3"),
        },
        RawDiscount {
            kind: 6,
            percentage: dec("0.0004"),
        },
    ];
    let mut raw = inbound();
    raw.final_total = Some(dec("27200"));
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts.len(), 1);
    assert_eq!(
        notes,
        vec![
            ReadNote::DiscountNotSent {
                discount_id: "6".to_owned(),
                percentage: dec("0"),
            },
            ReadNote::DiscountNotSent {
                discount_id: "9".to_owned(),
                percentage: dec("3"),
            }
        ]
    );
}

#[test]
fn trailing_zeros_of_the_column_scale_do_not_change_the_output() {
    let mut a = related();
    a.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("14.000"),
    }];
    let mut b = related();
    b.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("14"),
    }];
    let mut raw = inbound();
    raw.final_total = Some(dec("27520"));
    assert_eq!(
        map_ticket(&raw, &a, &options()),
        map_ticket(&raw, &b, &options())
    );
}

#[test]
fn percentages_outside_zero_to_hundred_are_invalid_and_the_limits_are_fine() {
    for bad in ["-0.001", "100.001", "-5"] {
        let mut rel = related();
        rel.discounts = vec![RawDiscount {
            kind: 1,
            percentage: dec(bad),
        }];
        assert_eq!(
            map_ticket(&inbound(), &rel, &options()),
            SourceRead::Invalid {
                external_id: "1".to_owned(),
                scale_code: Some("T001".to_owned()),
                problem: TicketProblem::DiscountOutOfRange {
                    discount_id: "1".to_owned()
                },
            },
            "{bad}"
        );
    }
    let mut rel = related();
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("100"),
    }];
    let mut full = inbound();
    full.final_total = Some(dec("0"));
    let (t, _) = finished(map_ticket(&full, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("32000"));
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("0"),
    }];
    let (t, _) = finished(map_ticket(&inbound(), &rel, &options()));
    assert!(t.discounts.is_empty());
}

#[test]
fn nulls_in_optional_columns_map_to_absent_fields() {
    let mut raw = inbound();
    raw.plate = None;
    raw.producer_id = None;
    raw.customer_id = None;
    let mut rel = related();
    rel.products = vec![];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert!(t.tractor_plate.is_none() && t.participants.is_empty() && t.product.is_none());
    assert!(notes.is_empty());
}

/// The hold's text without the "Ticket {código}: " prefix and the final period.
fn held(read: SourceRead) -> String {
    match read {
        SourceRead::Held {
            ticket, problem, ..
        } => {
            assert!(matches!(
                problem,
                TicketProblem::FinalWeightMismatch { .. }
                    | TicketProblem::FinalWeightNegative { .. }
            ));
            let text = texts::problem(&problem, Some(&ticket.scale_code), &ticket.external_id);
            text.strip_prefix(&format!("Ticket {}: ", ticket.scale_code))
                .and_then(|t| t.strip_suffix('.'))
                .expect("spec text")
                .to_owned()
        }
        other => panic!("expected a held ticket, got {other:?}"),
    }
}

fn discount(kind: i32, percentage: &str) -> RawDiscount {
    RawDiscount {
        kind,
        percentage: dec(percentage),
    }
}

#[test]
fn all_five_discounts_are_sent_with_their_names() {
    let mut rel = related();
    rel.discounts = vec![
        discount(5, "0.25"),
        discount(1, "10"),
        discount(4, "0.5"),
        discount(2, "2"),
        discount(3, "1"),
    ];
    let mut raw = inbound();
    raw.final_total = Some(dec("27600"));
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert!(notes.is_empty());
    let sent: Vec<(&str, &str, Decimal)> = t
        .discounts
        .iter()
        .map(|d| {
            (
                d.external_id.as_str(),
                d.name.as_deref().unwrap(),
                d.weight_kg,
            )
        })
        .collect();
    assert_eq!(
        sent,
        vec![
            ("1", "Umidade", dec("3200")),
            ("2", "Impureza", dec("640")),
            ("3", "Ardido", dec("320")),
            ("4", "Quebrado", dec("160")),
            ("5", "Avariado", dec("80")),
        ]
    );
}

#[test]
fn types_three_and_four_are_skipped_even_when_other_checks_would_fail() {
    for ticket_type in [3, 4] {
        let mut raw = inbound();
        raw.ticket_type = Some(ticket_type);
        raw.final_total = Some(dec("-1"));
        assert_eq!(
            map_ticket(&raw, &related(), &options()),
            SourceRead::Skipped {
                external_id: "1".to_owned(),
                scale_code: Some("T001".to_owned()),
                reason: SkipReason::UnsupportedTicketType {
                    ticket_type: ticket_type.to_string()
                },
            }
        );
    }
    let mut raw = inbound();
    raw.ticket_type = Some(7);
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Invalid {
            problem: TicketProblem::UnknownDirection { .. },
            ..
        }
    ));
}

#[test]
fn inbound_final_total_is_net_minus_the_discounts_within_one_kg() {
    let mut rel = related();
    rel.discounts = vec![discount(1, "13"), discount(2, "1")];
    // 32000 x 86% = 27520
    for (value, ok) in [
        ("27520", true),
        ("27520.0000001", true),
        ("27519.2", true),
        ("27521", true),
        ("27521.01", false),
        ("27518.99", false),
        ("32000", false),
    ] {
        let mut raw = inbound();
        raw.final_total = Some(dec(value));
        let read = map_ticket(&raw, &rel, &options());
        if ok {
            finished(read);
        } else {
            assert!(held(read).starts_with("o peso final não bate"), "{value}");
        }
    }
}

#[test]
fn float_noise_in_the_final_total_is_tolerated() {
    let mut raw = inbound();
    raw.net = 3540;
    raw.gross = 3540 + raw.tare;
    raw.final_total = Some(dec("3079.8"));
    let mut rel = related();
    rel.discounts = vec![discount(1, "13")];
    finished(map_ticket(&raw, &rel, &options()));
    raw.final_total = Some(dec("3079.799999999999"));
    finished(map_ticket(&raw, &rel, &options()));
}

#[test]
fn a_negative_final_total_holds_an_inbound_ticket_with_the_spec_text() {
    let mut raw = inbound();
    raw.final_total = Some(dec("-32000"));
    assert_eq!(
        held(map_ticket(&raw, &related(), &options())),
        "peso final negativo na balança (-32000 kg)"
    );
    // negative even when it is within 1 kg of the expected value (100% discount, expected 0)
    let mut rel = related();
    rel.discounts = vec![discount(1, "100")];
    raw.final_total = Some(dec("-0.5"));
    assert_eq!(
        held(map_ticket(&raw, &rel, &options())),
        "peso final negativo na balança (-0.5 kg)"
    );
    raw.final_total = Some(dec("0"));
    finished(map_ticket(&raw, &rel, &options()));
}

#[test]
fn a_missing_inbound_final_total_waits_and_is_not_an_error() {
    let mut raw = inbound();
    raw.final_total = None;
    let read = map_ticket(&raw, &related(), &options());
    let tare_at = DEFAULT_TIME_ZONE
        .from_local_datetime(&at(13, 14, 35).unwrap())
        .unwrap()
        .fixed_offset();
    assert!(matches!(
        read,
        SourceRead::Open { closing_since: Some(since), details: Some(_), .. } if since == tare_at
    ));
    assert!(!is_finished(&raw));
    raw.tare_at = None;
    assert!(matches!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Open {
            closing_since: None,
            ..
        }
    ));
    raw.final_total = Some(dec("32000"));
    assert!(is_finished(&raw));
}

#[test]
fn outbound_final_total_is_never_compared() {
    let mut raw = inbound();
    raw.ticket_type = Some(1);
    raw.tare_at = at(13, 14, 20);
    raw.gross_at = at(13, 14, 35);
    for value in [Some("32000"), Some("34000"), Some("0"), Some("-5"), None] {
        raw.final_total = value.map(dec);
        let (t, _) = finished(map_ticket(&raw, &related(), &options()));
        assert_eq!(t.direction, Direction::Outbound);
        assert!(is_finished(&raw));
    }
    // discount rows on an outbound ticket are not sent and do not matter
    let mut rel = related();
    rel.discounts = vec![discount(1, "14")];
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert!(t.discounts.is_empty());
}

#[test]
fn final_total_boundaries_are_exact() {
    let mut rel = related();
    rel.discounts = vec![discount(1, "13"), discount(2, "1")];
    // expected 32000 x 86% = 27520
    for (value, ok) in [
        ("27519", true),
        ("27521", true),
        ("27518.999", false),
        ("27521.001", false),
    ] {
        let mut raw = inbound();
        raw.final_total = Some(dec(value));
        let read = map_ticket(&raw, &rel, &options());
        if ok {
            finished(read);
        } else {
            assert!(held(read).starts_with("o peso final não bate"), "{value}");
        }
    }
}

#[test]
fn the_check_uses_the_unrounded_kg_and_the_spec_text() {
    // net 31001 x 13.333% = 4133.36333: the system value is 31001 - 4133.36333 = 26867.63667
    let mut raw = inbound();
    raw.gross = 47001;
    raw.net = 31001;
    raw.final_total = Some(dec("26868.63667"));
    let mut rel = related();
    rel.discounts = vec![discount(1, "13.333")];
    finished(map_ticket(&raw, &rel, &options()));
    raw.final_total = Some(dec("26868.64"));
    assert_eq!(
        held(map_ticket(&raw, &rel, &options())),
        "o peso final não bate com o da balança (sistema 26867.637 kg, balança 26868.64 kg)"
    );
}

#[test]
fn two_rows_of_the_same_discount_id_use_the_highest_and_the_check_holds_when_bj_summed_them() {
    // The app sends the highest row (14 and 18 -> 18%); a final total that summed both rows
    // (32% -> 21760) differs from the expected 26240 by far more than 1 kg and holds the ticket.
    let mut rel = related();
    rel.discounts = vec![discount(1, "14"), discount(1, "18")];
    let mut raw = inbound();
    raw.final_total = Some(dec("26240"));
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts.len(), 1);
    assert_eq!(t.discounts[0].weight_kg, dec("5760"));
    raw.final_total = Some(dec("21760"));
    assert_eq!(
        held(map_ticket(&raw, &rel, &options())),
        "o peso final não bate com o da balança (sistema 26240 kg, balança 21760 kg)"
    );
}

#[test]
fn discounts_three_to_five_without_one_or_two_are_sent() {
    let mut rel = related();
    rel.discounts = vec![discount(3, "1"), discount(5, "0.5")];
    let mut raw = inbound();
    raw.final_total = Some(dec("31520"));
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    let ids: Vec<_> = t.discounts.iter().map(|d| d.external_id.as_str()).collect();
    assert_eq!(ids, ["3", "5"]);
}

#[test]
fn a_hundred_percent_discount_with_a_zero_final_total_is_accepted() {
    let mut rel = related();
    rel.discounts = vec![discount(1, "100")];
    let mut raw = inbound();
    raw.final_total = Some(dec("0"));
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("32000"));
}

#[test]
fn types_three_and_four_are_skipped_before_code_weights_and_row_checks() {
    for ticket_type in [3, 4] {
        let mut raw = inbound();
        raw.ticket_type = Some(ticket_type);
        raw.code = None;
        raw.net = 0;
        raw.gross = 0;
        raw.tare = 0;
        raw.final_total = None;
        let read = map_ticket(&raw, &related(), &options());
        assert_eq!(
            read,
            SourceRead::Skipped {
                external_id: "1".to_owned(),
                scale_code: None,
                reason: SkipReason::UnsupportedTicketType {
                    ticket_type: ticket_type.to_string()
                },
            }
        );
        let mut rel = related();
        rel.undecodable = true;
        assert!(matches!(
            map_ticket(&raw, &rel, &options()),
            SourceRead::Skipped { .. }
        ));
    }
}

#[test]
fn extreme_decimal_values_never_panic() {
    let mut rel = related();
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: Decimal::MAX,
    }];
    assert!(matches!(
        map_ticket(&inbound(), &rel, &options()),
        SourceRead::Invalid {
            problem: TicketProblem::DiscountOutOfRange { .. },
            ..
        }
    ));
    let mut raw = inbound();
    raw.final_total = Some(Decimal::MAX);
    assert_eq!(
        held(map_ticket(&raw, &related(), &options())),
        "o peso final não bate com o da balança (sistema 32000 kg, balança 79228162514264337593543950335 kg)"
    );
    raw.final_total = Some(Decimal::MIN);
    assert!(held(map_ticket(&raw, &related(), &options())).starts_with("peso final negativo"));
}

#[test]
fn trailer_plates_are_both_columns_trimmed_and_blank_ones_dropped() {
    let mut raw = inbound();
    raw.trailer_1 = Some(" CAR1A11 ".to_owned());
    raw.trailer_2 = Some("CAR2B22".to_owned());
    let (t, _) = finished(map_ticket(&raw, &related(), &options()));
    assert_eq!(t.trailer_plates, ["CAR1A11", "CAR2B22"]);
    raw.trailer_1 = Some("  ".to_owned());
    raw.trailer_2 = Some("CAR2B22".to_owned());
    let (t, _) = finished(map_ticket(&raw, &related(), &options()));
    assert_eq!(t.trailer_plates, ["CAR2B22"]);
}

#[test]
fn a_held_ticket_carries_the_ticket_as_the_scale_has_it() {
    let mut raw = inbound();
    raw.final_total = Some(dec("31000"));
    match map_ticket(&raw, &related(), &options()) {
        SourceRead::Held {
            ticket,
            problem:
                TicketProblem::FinalWeightMismatch {
                    system_kg,
                    scale_kg,
                },
            ..
        } => {
            assert_eq!(ticket.external_id, "1");
            assert_eq!(ticket.gross_weight_kg, 48000);
            assert_eq!((system_kg, scale_kg), (dec("32000"), dec("31000")));
        }
        other => panic!("expected Held, got {other:?}"),
    }
}

#[test]
fn a_ticket_weighed_after_the_update_has_no_tolerance() {
    let mut raw = inbound();
    raw.final_total = Some(dec("32000.001"));
    finished(map_ticket(&raw, &related(), &options()));
    assert!(held(map_ticket(&raw, &related(), &exact())).starts_with("o peso final não bate"));
    raw.final_total = Some(dec("32000"));
    finished(map_ticket(&raw, &related(), &exact()));
}

fn discounts_kg(raw: &RawTicket, rel: &Related, options: &MapOptions) -> Vec<Decimal> {
    let (t, _) = finished(map_ticket(raw, rel, options));
    t.discounts.iter().map(|d| d.weight_kg).collect()
}

#[test]
fn the_discounts_add_up_to_the_scale_final_weight_to_the_gram() {
    let mut raw = inbound();
    raw.net = 33333;
    raw.gross = raw.net + raw.tare;
    let mut rel = related();
    rel.discounts = vec![discount(1, "1.125"), discount(2, "1.375")];
    raw.final_total = Some(dec("32499.675"));
    let sent = discounts_kg(&raw, &rel, &exact());
    assert_eq!(sent, [dec("374.996"), dec("458.329")]);
    assert_eq!(
        Decimal::from(raw.net) - sent.iter().sum::<Decimal>(),
        dec("32499.675")
    );
}

#[test]
fn the_largest_discount_takes_the_gram_left_over_only_after_the_update() {
    let mut raw = inbound();
    raw.net = 33340;
    raw.gross = raw.net + raw.tare;
    let mut rel = related();
    rel.discounts = vec![
        discount(1, "2.001"),
        discount(2, "1.001"),
        discount(3, "1.001"),
    ];
    // 667.1334 + 333.7334 + 333.7334 = 1334.6002: the final is 32005.3998, 32005.4 to the gram
    raw.final_total = Some(dec("32005.3998"));
    let old = [dec("667.133"), dec("333.733"), dec("333.733")];
    assert_eq!(discounts_kg(&raw, &rel, &options()), old);
    assert_eq!(
        discounts_kg(&raw, &rel, &exact()),
        [dec("667.134"), dec("333.733"), dec("333.733")]
    );
    let mut since = options();
    since.exact_weight_since = DEFAULT_TIME_ZONE
        .with_ymd_and_hms(2026, 10, 13, 14, 35, 0)
        .unwrap()
        .to_utc();
    assert_eq!(discounts_kg(&raw, &rel, &since)[0], dec("667.134"));
    since.exact_weight_since += chrono::Duration::seconds(1);
    assert_eq!(discounts_kg(&raw, &rel, &since), old);
}

#[test]
fn float_noise_never_holds_a_ticket_weighed_after_the_update() {
    let strict = exact();
    let mut raw = inbound();
    raw.net = 3540;
    raw.gross = 3540 + raw.tare;
    let mut rel = related();
    rel.discounts = vec![discount(1, "13")];
    for noise in [
        "3079.8",
        "3079.799999999999",
        "3079.800000000001",
        "3079.799999",
    ] {
        raw.final_total = Some(dec(noise));
        finished(map_ticket(&raw, &rel, &strict));
    }
    raw.final_total = Some(dec("3079.79"));
    assert!(held(map_ticket(&raw, &rel, &strict)).starts_with("o peso final não bate"));
}

#[test]
fn a_difference_below_a_gram_goes_with_the_scale_final_weight() {
    let mut raw = inbound();
    let mut rel = related();
    rel.discounts = vec![discount(1, "13"), discount(2, "1")];
    // 32000 x 86% = 27520
    for (value, sent) in [
        ("27520.0009", "27520.001"),
        ("27519.9991", "27519.999"),
        ("27520.0004", "27520"),
    ] {
        raw.final_total = Some(dec(value));
        let kg = discounts_kg(&raw, &rel, &exact());
        let final_kg = Decimal::from(raw.net) - kg.iter().sum::<Decimal>();
        assert_eq!(final_kg, dec(sent), "{value}");
    }
    for value in ["27520.001", "27519.999"] {
        raw.final_total = Some(dec(value));
        assert!(held(map_ticket(&raw, &rel, &exact())).starts_with("o peso final não bate"));
    }
}

#[test]
fn a_percentage_with_more_than_three_places_is_applied_whole_after_the_update() {
    let mut raw = inbound();
    let mut rel = related();
    rel.discounts = vec![discount(1, "2.34567")];
    // 32000 x 2.34567% = 750.6144; with 3 places it would be 750.72, 105 g away
    raw.final_total = Some(dec("31249.3856"));
    let (t, notes) = finished(map_ticket(&raw, &rel, &exact()));
    assert_eq!(t.discounts[0].discount_percentage, Some(dec("2.346")));
    assert_eq!(t.discounts[0].weight_kg, dec("750.614"));
    assert_eq!(notes.len(), 1);
    assert_eq!(discounts_kg(&raw, &rel, &options()), [dec("750.72")]);
}

#[test]
fn a_noisy_percentage_leaves_no_note_after_the_update() {
    let mut raw = inbound();
    let mut rel = related();
    rel.discounts = vec![discount(1, "13.000000000000002")];
    raw.final_total = Some(dec("27839.9999999999"));
    let (t, notes) = finished(map_ticket(&raw, &rel, &exact()));
    assert_eq!(t.discounts[0].weight_kg, dec("4160"));
    assert!(notes.is_empty());
    rel.discounts = vec![discount(1, "100")];
    raw.final_total = Some(dec("-0.0000001"));
    let (t, _) = finished(map_ticket(&raw, &rel, &exact()));
    assert_eq!(t.discounts[0].weight_kg, dec("32000"));
}

#[test]
fn a_negative_zero_final_total_is_zero_not_negative() {
    let mut rel = related();
    rel.discounts = vec![discount(1, "100")];
    let mut raw = inbound();
    let negative_zero = Decimal::from_str("-0").unwrap();
    raw.final_total = Some(negative_zero);
    finished(map_ticket(&raw, &rel, &options()));
    raw.final_total = Some(Decimal::from_f64_retain(-0.0).unwrap());
    finished(map_ticket(&raw, &rel, &options()));
    // without discounts -0.0 is 32000 kg away from the net: a mismatch, not "negativo"
    assert_eq!(
        held(map_ticket(&raw, &related(), &options())),
        "o peso final não bate com o da balança (sistema 32000 kg, balança 0 kg)"
    );
}

#[test]
fn a_noisy_percentage_that_rounds_to_zero_sends_no_discount_and_passes_the_check() {
    for noise in ["0.0000000001", "0.0004", "-0.0000000001", "-0.0004"] {
        let mut rel = related();
        rel.discounts = vec![discount(1, noise), discount(2, "1")];
        let mut raw = inbound();
        raw.final_total = Some(dec("31680"));
        let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
        let ids: Vec<_> = t.discounts.iter().map(|d| d.external_id.as_str()).collect();
        assert_eq!(ids, ["2"], "{noise}");
        assert!(notes.is_empty(), "{noise}");
    }
}

#[test]
fn skipped_types_count_as_finished_whatever_their_weights_and_code() {
    for ticket_type in [3, 4] {
        let mut raw = inbound();
        raw.ticket_type = Some(ticket_type);
        raw.code = None;
        raw.gross = 0;
        raw.tare = 0;
        raw.net = 0;
        raw.final_total = None;
        assert!(is_finished(&raw), "{ticket_type}");
    }
}

#[test]
fn a_null_ticket_type_is_finished_and_an_error_not_open() {
    let mut raw = inbound();
    raw.ticket_type = None;
    raw.final_total = None;
    assert!(is_finished(&raw));
    assert_eq!(
        map_ticket(&raw, &related(), &options()),
        SourceRead::Invalid {
            external_id: "1".to_owned(),
            scale_code: Some("T001".to_owned()),
            problem: TicketProblem::UnknownDirection {
                value: "vazio".to_owned()
            },
        }
    );
}
