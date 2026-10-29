use std::collections::HashMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use scale_core::{
    DEFAULT_TIME_ZONE, Direction, PartnerType, ReadNote, SkipReason, SourceRead, TicketProblem,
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
        plate: Some(" ABC1D23 ".to_owned()),
        producer_id: Some(10),
        customer_id: Some(11),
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
        assert_eq!(
            map_ticket(&raw, &related(), &options()),
            SourceRead::Open {
                external_id: "1".to_owned()
            }
        );
    }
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
    let (t, notes) = finished(map_ticket(&inbound(), &rel, &options()));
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

    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("13.33375"),
    }];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("4133.463"));
    assert_eq!(
        notes,
        vec![ReadNote::DiscountRounded {
            discount_id: "1".to_owned(),
            computed_kg: dec("4133.4625"),
            sent_kg: dec("4133.463"),
        }]
    );
}

#[test]
fn rounding_goes_half_up() {
    let mut raw = inbound();
    raw.gross = 20000 + 1;
    raw.tare = 1;
    raw.net = 20000;
    let mut rel = related();
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("0.00025"),
    }];
    let (t, notes) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("0.05"));
    assert!(notes.is_empty());
    rel.discounts = vec![RawDiscount {
        kind: 1,
        percentage: dec("0.0000025"),
    }];
    let (t, _) = finished(map_ticket(&raw, &rel, &options()));
    assert_eq!(t.discounts[0].weight_kg, dec("0.001"));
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
            kind: 3,
            percentage: dec("2"),
        },
        RawDiscount {
            kind: 3,
            percentage: dec("3"),
        },
    ];
    let (t, notes) = finished(map_ticket(&inbound(), &rel, &options()));
    assert_eq!(t.discounts.len(), 1);
    assert_eq!(
        notes,
        vec![ReadNote::DiscountNotSent {
            discount_id: "3".to_owned()
        }]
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
    assert_eq!(
        map_ticket(&inbound(), &a, &options()),
        map_ticket(&inbound(), &b, &options())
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
    let (t, _) = finished(map_ticket(&inbound(), &rel, &options()));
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
