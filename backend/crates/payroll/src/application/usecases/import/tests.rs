use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::commit::{
    CommitImportDependencies, CommitImportRequest, CommitImportResponse, CommitImportUseCase,
    CommitOutcome,
};
use super::validate::{ValidateImportRequest, ValidateImportUseCase};
use crate::application::import::xlsx::tests::{
    CODE, LITERAL_CODE, book_from_csv, from_csv, number,
};
use crate::application::ports::clock::FixedClock;
use crate::application::repositories::fakes::store::AttachFailure;
use crate::application::usecases::fixtures::{
    World, closed_month, conflict_code, folha, forbidden, interrupted, member, rule_code,
};
use crate::application::usecases::run::ReportedTotalsInput;
use crate::enterprise::entities::rubric::farm_october_2026;
use crate::enterprise::value_objects::kinds::{ImportStatus, RunSource};
use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET, employees};

fn money(cents: i64) -> String {
    format!("{},{:02}", cents / 100, cents % 100)
}

pub fn october_csv() -> String {
    let mut csv = String::from(
        "competencia;tipo_folha;cpf;nome;cargo;salario_base;horas_mes;codigo_rubrica;referencia;valor;base_inss;base_fgts;valor_fgts;base_irrf\n",
    );
    for employee in employees() {
        for line in &employee.lines {
            csv.push_str(&format!(
                "10/2026;mensal;{};{};{};{};{};{};{};{};{};{};{};{}\n",
                employee.cpf,
                employee.name,
                employee.job_title,
                money(employee.base_salary),
                money(i64::from(employee.monthly_hours)),
                line.code,
                line.reference
                    .map(|reference| format!("{},{:03}", reference / 1000, reference % 1000))
                    .unwrap_or_default(),
                money(line.amount),
                money(employee.inss_base),
                money(employee.fgts_base),
                money(employee.fgts_amount),
                money(employee.irrf_base),
            ));
        }
    }
    csv
}

struct Setup {
    world: World,
    storage: Arc<InMemoryFileStorage>,
}

fn setup() -> Setup {
    let mut world = World::farm();
    for rubric in farm_october_2026(world.company_id, Utc::now()) {
        world.store.put_rubric(rubric);
    }
    for employee in employees() {
        let partner = Uuid::now_v7();
        world.directories = world
            .directories
            .clone()
            .partner(world.company_id, partner, &employee.cpf, employee.name)
            .employee(world.company_id, Uuid::now_v7(), partner);
    }
    Setup {
        world,
        storage: Arc::new(InMemoryFileStorage::default()),
    }
}

fn clock(at: &str) -> Arc<FixedClock> {
    Arc::new(FixedClock(at.parse::<DateTime<Utc>>().unwrap()))
}

fn validate(setup: &Setup, at: &str) -> ValidateImportUseCase {
    ValidateImportUseCase::new(
        setup.world.store.clone(),
        setup.world.store.clone(),
        setup.world.directories(),
        setup.world.directories(),
        setup.storage.clone(),
        clock(at),
    )
}

fn commit(setup: &Setup, at: &str) -> CommitImportUseCase {
    CommitImportUseCase::new(CommitImportDependencies {
        import_repository: setup.world.store.clone(),
        document_repository: setup.world.store.clone(),
        run_repository: setup.world.store.clone(),
        rubric_repository: setup.world.store.clone(),
        partner_directory: setup.world.directories(),
        employee_directory: setup.world.directories(),
        storage: setup.storage.clone(),
        clock: clock(at),
    })
}

fn request(bytes: Vec<u8>) -> ValidateImportRequest {
    ValidateImportRequest {
        competence: "2026-10-01".parse().unwrap(),
        run_type: "monthly".to_string(),
        mapping_id: None,
        columns: None,
        file_name: Some("folha-10-2026.csv".to_string()),
        bytes,
    }
}

fn commit_request(import_id: Uuid) -> CommitImportRequest {
    CommitImportRequest {
        import_id,
        reported: ReportedTotalsInput {
            earnings: REPORTED_EARNINGS,
            deductions: REPORTED_DEDUCTIONS,
            net: REPORTED_NET,
        },
        label: None,
        reason: None,
        base_number: None,
    }
}

const NOW: &str = "2026-11-05T12:00:00Z";

#[tokio::test]
async fn the_october_csv_validates_and_commits_once() {
    let setup = setup();
    let actor = folha(setup.world.company_id);

    let validated = validate(&setup, NOW)
        .handle(&actor, request(october_csv().into_bytes()))
        .await
        .unwrap();

    assert_eq!(
        validated.data.status(),
        ImportStatus::Validated,
        "{:?}",
        validated.data.problems()
    );
    assert_eq!(validated.data.problems(), []);
    assert_eq!(validated.employees, 5);
    assert_eq!(validated.totals.earnings, REPORTED_EARNINGS);
    assert_eq!(validated.totals.deductions, REPORTED_DEDUCTIONS);
    assert_eq!(validated.totals.net, REPORTED_NET);
    assert_eq!(validated.detected.separator, Some(';'));
    assert_eq!(setup.storage.keys().len(), 1);
    assert!(setup.world.store.runs.lock().unwrap().is_empty());

    let first = commit(&setup, "2026-11-06T11:59:59Z")
        .handle(&actor, commit_request(validated.data.id()))
        .await
        .unwrap();
    let CommitOutcome::Recorded(detail) = first.data else {
        panic!("expected a recorded run");
    };
    assert_eq!(detail.version.number(), 1);
    assert_eq!(detail.version.source(), RunSource::FileImport);
    assert_eq!(detail.version.import_id(), Some(validated.data.id()));
    assert_eq!(detail.totals.net, REPORTED_NET);
    assert_eq!(detail.warnings, []);

    let again = commit(&setup, "2026-11-07T12:00:00Z")
        .handle(&actor, commit_request(validated.data.id()))
        .await
        .unwrap();
    let CommitOutcome::Recorded(same) = again.data else {
        panic!("expected the same run");
    };
    assert_eq!(same.version.id(), detail.version.id());
    assert_eq!(setup.world.store.versions.lock().unwrap().len(), 1);
    assert_eq!(
        setup.world.store.action_names(),
        ["payroll.import.run", "payroll.run.record"]
    );
}

#[tokio::test]
async fn the_october_sheet_reads_as_its_csv_and_follows_the_same_rules() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let month = "2026-10-01".parse().unwrap();
    let store = &setup.world.store;
    let sheet = from_csv(&october_csv());
    let recorded =
        |response: CommitImportResponse| matches!(response.data, CommitOutcome::Recorded(_));

    let validated = validate(&setup, NOW)
        .handle(&actor, request(sheet.clone()))
        .await
        .unwrap();
    assert_eq!(validated.data.problems(), []);
    assert_eq!(validated.data.format().as_str(), "xlsx");
    assert_eq!(validated.employees, 5);
    assert_eq!(validated.totals.earnings, REPORTED_EARNINGS);
    assert_eq!(validated.totals.net, REPORTED_NET);
    assert_eq!(validated.detected.separator, None);
    assert_eq!(validated.detected.encoding, None);
    assert!(store.runs.lock().unwrap().is_empty());

    store.closed_months.close(setup.world.company_id, month);
    let refused = commit(&setup, NOW)
        .handle(&actor, commit_request(validated.data.id()))
        .await;
    assert_eq!(closed_month(refused.map(recorded)), "2026-10-01");
    assert!(store.runs.lock().unwrap().is_empty());
    store.closed_months.reopen(setup.world.company_id, month);

    for _ in 0..2 {
        let answer = commit(&setup, NOW)
            .handle(&actor, commit_request(validated.data.id()))
            .await
            .unwrap();
        assert!(recorded(answer));
    }
    let again = validate(&setup, NOW)
        .handle(&actor, request(sheet))
        .await
        .unwrap();
    let refused = commit(&setup, NOW)
        .handle(&actor, commit_request(again.data.id()))
        .await;
    assert_eq!(conflict_code(refused.map(recorded)), "run_changed");
    assert_eq!(store.versions.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_wrong_line_of_a_sheet_is_reported_by_its_number_and_blocks_the_whole_file() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let broken = october_csv().replacen(";998;", ";9999;", 1);

    let failed = validate(&setup, NOW)
        .handle(&actor, request(from_csv(&broken)))
        .await
        .unwrap();

    assert_eq!(failed.data.status(), ImportStatus::Failed);
    let problem = &failed.data.problems()[0];
    assert_eq!(problem.code, "rubric_not_found");
    assert_eq!(problem.row, Some(5));
    assert_eq!(
        rule_code(
            commit(&setup, NOW)
                .handle(&actor, commit_request(failed.data.id()))
                .await
                .map(|response| matches!(response.data, CommitOutcome::Recorded(_)))
        ),
        "import_failed"
    );
    assert!(setup.world.store.runs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_a_sheet_hides_is_told_and_what_it_leaves_in_doubt_is_refused() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let validated = async |bytes: Vec<u8>| {
        let answer = validate(&setup, NOW)
            .handle(&actor, request(bytes))
            .await
            .unwrap();
        let problems: Vec<(String, Option<u32>)> = answer
            .data
            .problems()
            .iter()
            .map(|problem| (problem.code.clone(), problem.row))
            .collect();
        (answer.data.status(), problems)
    };

    let mut hiding = book_from_csv(&october_csv());
    hiding.sheet = hiding
        .sheet
        .replacen("</row><row>", "</row><row hidden=\"1\">", 1);
    assert_eq!(
        validated(hiding.file()).await,
        (
            ImportStatus::Validated,
            vec![("hidden_rows_read".to_string(), None)]
        )
    );

    for style in [CODE, LITERAL_CODE] {
        let mut zeros = book_from_csv(&october_csv());
        zeros.sheet = zeros
            .sheet
            .replacen(&number("998", 0), &number("998", style), 1);
        assert_eq!(
            validated(zeros.file()).await,
            (
                ImportStatus::Failed,
                vec![("rubric_zeros_lost".to_string(), Some(5))]
            )
        );
    }

    let repeated = october_csv().replacen(";valor_fgts", ";Valor", 1);
    for bytes in [from_csv(&repeated), repeated.into_bytes()] {
        let (status, problems) = validated(bytes).await;
        assert_eq!(status, ImportStatus::Failed);
        assert!(problems.contains(&("column_repeated".to_string(), Some(1))));
    }
}

#[tokio::test]
async fn a_cpf_that_excel_kept_as_a_number_gets_its_zeros_back() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let csv = october_csv()
        + "10/2026;mensal;01234567890;;Tratorista;1000,00;220,00;8781;;1000,00;1000,00;1000,00;80,00;1000,00\n";

    let validated = validate(&setup, NOW)
        .handle(&actor, request(from_csv(&csv)))
        .await
        .unwrap();

    let problems = validated.data.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].code, "employee_not_found");
    assert!(problems[0].message.contains("012.***.***-90"));
}

#[tokio::test]
async fn a_second_import_of_the_same_month_is_a_new_version() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    for base in [None, Some(1)] {
        let validated = validate(&setup, NOW)
            .handle(&actor, request(october_csv().into_bytes()))
            .await
            .unwrap();
        let without_base = commit(&setup, NOW)
            .handle(&actor, commit_request(validated.data.id()))
            .await;
        if base.is_some() {
            assert_eq!(
                conflict_code(
                    without_base
                        .map(|response| matches!(response.data, CommitOutcome::Recorded(_)))
                ),
                "run_changed"
            );
            let mut onto = commit_request(validated.data.id());
            onto.base_number = base;
            commit(&setup, NOW).handle(&actor, onto).await.unwrap();
        } else {
            without_base.unwrap();
        }
    }

    let numbers: Vec<i32> = setup
        .world
        .store
        .versions
        .lock()
        .unwrap()
        .iter()
        .map(|version| version.number())
        .collect();
    assert_eq!(numbers, [1, 2]);
    assert_eq!(
        setup.world.store.versions.lock().unwrap()[1].reason(),
        Some("Importado de arquivo")
    );
}

#[tokio::test]
async fn a_stored_file_that_no_longer_matches_its_hash_records_nothing() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let validated = validate(&setup, NOW)
        .handle(&actor, request(october_csv().into_bytes()))
        .await
        .unwrap();
    let key = setup.storage.keys()[0].clone();
    setup.storage.insert(&key, b"cpf;valor\n1;2\n");

    assert_eq!(
        conflict_code(
            commit(&setup, NOW)
                .handle(&actor, commit_request(validated.data.id()))
                .await
                .map(|response| matches!(response.data, CommitOutcome::Recorded(_)))
        ),
        "import_file_changed"
    );
    assert!(setup.world.store.runs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_ambiguous_reference_in_a_comma_file_warns_and_long_codes_are_cut() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let employee = &employees()[0];
    let csv = format!(
        "competencia,tipo_folha,cpf,nome,cargo,salario_base,horas_mes,codigo_rubrica,referencia,valor,base_inss,base_fgts,valor_fgts,base_irrf\n10/2026,mensal,{},{},Tratorista,2900.00,220.00,8781,30.000,2900.00,2900.00,2900.00,232.00,2900.00\n10/2026,mensal,{},{},Tratorista,2900.00,220.00,{},,1.00,2900.00,2900.00,232.00,2900.00\n",
        employee.cpf,
        employee.name,
        employee.cpf,
        employee.name,
        "X".repeat(40)
    );

    let validated = validate(&setup, NOW)
        .handle(&actor, request(csv.into_bytes()))
        .await
        .unwrap();

    let problems = validated.data.problems();
    assert!(
        problems
            .iter()
            .any(|problem| problem.code == "number_ambiguous"),
        "{problems:?}"
    );
    let unknown = problems
        .iter()
        .find(|problem| problem.code == "rubric_not_found")
        .unwrap();
    assert!(unknown.message.contains(&"X".repeat(12)));
    assert!(!unknown.message.contains(&"X".repeat(13)));
}

#[tokio::test]
async fn an_expired_or_failed_import_records_nothing() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let validated = validate(&setup, NOW)
        .handle(&actor, request(october_csv().into_bytes()))
        .await
        .unwrap();

    assert_eq!(
        conflict_code(
            commit(&setup, "2026-11-06T12:00:01Z")
                .handle(&actor, commit_request(validated.data.id()))
                .await
                .map(|response| matches!(response.data, CommitOutcome::Recorded(_)))
        ),
        "import_expired"
    );

    let broken = october_csv().replacen(&employees()[2].cpf, "52998224724", 1);
    let failed = validate(&setup, NOW)
        .handle(&actor, request(broken.into_bytes()))
        .await
        .unwrap();
    assert_eq!(failed.data.status(), ImportStatus::Failed);
    let problem = &failed.data.problems()[0];
    assert_eq!(problem.code, "cpf_invalid");
    assert!(
        problem.message.contains("529.***.***-24"),
        "{}",
        problem.message
    );
    assert!(!problem.message.contains("52998224724"));
    assert_eq!(
        rule_code(
            commit(&setup, NOW)
                .handle(&actor, commit_request(failed.data.id()))
                .await
                .map(|response| matches!(response.data, CommitOutcome::Recorded(_)))
        ),
        "import_failed"
    );
    assert!(setup.world.store.runs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn matching_problems_are_reported_by_line_without_names() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let first = &employees()[0];
    let unknown_cpf = "11144477735";
    let csv = october_csv()
        .replacen(";998;", ";9999;", 1)
        .replacen(first.name, "Outro Nome", 1)
        + &format!(
            "10/2026;mensal;{unknown_cpf};;Tratorista;1000,00;220,00;8781;;1000,00;1000,00;1000,00;80,00;1000,00\n"
        );

    let validated = validate(&setup, NOW)
        .handle(&actor, request(csv.into_bytes()))
        .await
        .unwrap();

    let codes: Vec<(&str, Option<u32>)> = validated
        .data
        .problems()
        .iter()
        .map(|problem| (problem.code.as_str(), problem.row))
        .collect();
    assert!(codes.contains(&("name_mismatch", Some(2))), "{codes:?}");
    assert!(codes.contains(&("rubric_not_found", Some(5))), "{codes:?}");
    assert!(
        codes.contains(&("employee_not_found", Some(25))),
        "{codes:?}"
    );
    assert_eq!(validated.data.status(), ImportStatus::Failed);
    for problem in validated.data.problems() {
        assert!(!problem.message.contains("Fictício"), "{}", problem.message);
        assert!(
            !problem.message.contains(unknown_cpf),
            "{}",
            problem.message
        );
    }
}

#[tokio::test]
async fn refuses_xls_oversized_files_and_members_without_folha() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let usecase = validate(&setup, NOW);

    let mut xls = request(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1rest".to_vec());
    xls.file_name = Some("folha.xls".to_string());
    assert!(matches!(
        usecase.handle(&actor, xls).await.map(|response| response.employees),
        Err(UseCaseError::Domain(DomainError::Invalid { field: "file", message })) if message.contains(".xlsx")
    ));
    assert!(matches!(
        usecase
            .handle(&actor, request(vec![b'a'; 5 * 1024 * 1024 + 1]))
            .await
            .map(|response| response.employees),
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            ..
        }))
    ));
    let xlsx = usecase
        .handle(&actor, request(b"PK\x03\x04rest".to_vec()))
        .await
        .unwrap();
    assert_eq!(xlsx.data.problems()[0].code, "file_unreadable");
    assert_eq!(xlsx.data.status(), ImportStatus::Failed);
    assert_eq!(
        forbidden(
            usecase
                .handle(
                    &member(setup.world.company_id, &["payroll:create"]),
                    request(october_csv().into_bytes())
                )
                .await
                .map(|response| response.employees)
        ),
        "payroll:read"
    );
}

#[tokio::test]
async fn a_save_that_answers_an_error_is_a_success_only_when_its_record_is_there() {
    for (failure, recorded) in [
        (AttachFailure::BeforeCommit, false),
        (AttachFailure::AfterCommit, true),
        (AttachFailure::Unreachable, true),
    ] {
        let setup = setup();
        let store = setup.world.store.clone();
        *store.attach_failure.lock().unwrap() = Some(failure);

        let answer = validate(&setup, NOW)
            .handle(
                &folha(setup.world.company_id),
                request(october_csv().into_bytes()),
            )
            .await;

        let kept: Vec<String> = store
            .documents
            .lock()
            .unwrap()
            .iter()
            .map(|document| document.storage_key())
            .collect();
        assert_eq!(kept.len(), usize::from(recorded));
        assert_eq!(setup.storage.keys(), kept);
        match answer {
            Ok(response) => {
                assert!(failure == AttachFailure::AfterCommit);
                assert_eq!(store.imports.lock().unwrap()[0].id(), response.data.id());
            }
            Err(error) => {
                assert!(failure != AttachFailure::AfterCommit);
                assert!(matches!(error, UseCaseError::Repository(_)));
            }
        }
    }
}

#[tokio::test]
async fn an_interrupted_import_leaves_only_a_file_with_a_record() {
    for (failure, recorded) in [
        (AttachFailure::HangsBeforeCommit, 0),
        (AttachFailure::HangsAfterCommit, 1),
    ] {
        let setup = setup();
        *setup.world.store.attach_failure.lock().unwrap() = Some(failure);
        let actor = folha(setup.world.company_id);
        let usecase = validate(&setup, NOW);

        interrupted(usecase.handle(&actor, request(october_csv().into_bytes()))).await;

        assert_eq!(setup.world.store.imports.lock().unwrap().len(), recorded);
        assert_eq!(setup.storage.keys().len(), recorded);
    }
}

#[tokio::test]
async fn an_import_of_a_closed_month_records_nothing_until_it_reopens() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let month = "2026-10-01".parse().unwrap();
    let store = &setup.world.store;
    store.closed_months.close(setup.world.company_id, month);
    let validated = validate(&setup, NOW)
        .handle(&actor, request(october_csv().into_bytes()))
        .await
        .unwrap();

    let refused = commit(&setup, NOW)
        .handle(&actor, commit_request(validated.data.id()))
        .await;
    assert_eq!(
        closed_month(refused.map(|response| matches!(response.data, CommitOutcome::Recorded(_)))),
        "2026-10-01"
    );
    assert!(store.runs.lock().unwrap().is_empty());

    store.closed_months.reopen(setup.world.company_id, month);
    commit(&setup, NOW)
        .handle(&actor, commit_request(validated.data.id()))
        .await
        .unwrap();
    assert_eq!(store.versions.lock().unwrap().len(), 1);
}
