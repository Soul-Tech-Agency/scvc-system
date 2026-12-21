#![cfg(feature = "typeset")]

use std::time::Duration;

use serde_json::json;
use shared_kernel::typeset::{Job, Program, Typesetter};
use uuid::Uuid;

const PROGRAM: Program = Program::new(
    "memory_document",
    r#"#let tree = json(bytes(sys.inputs.tree))
#set page(paper: "a4", margin: 25mm)
#set par(justify: true)
#for line in tree.lines { par(text(line)) }
"#,
);

const WARM_UP: usize = 30;
const COMPILES: usize = 230;
const GROWTH_LIMIT_KB: u64 = 64 * 1024;

fn resident_kb() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|statm| statm.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages * 4)
        .unwrap_or(0)
}

#[tokio::test]
async fn memory_stays_flat_over_many_distinct_compiles() {
    let typesetter = Typesetter::new(1).unwrap();
    let mut after_warm_up = 0;
    for index in 0..COMPILES {
        let lines: Vec<String> = (0..20)
            .map(|line| {
                format!(
                    "Documento {index}, linha {line}: contrato de compra de soja número {}",
                    index * 31 + line
                )
            })
            .collect();
        let bytes = serde_json::to_vec(&json!({ "lines": lines })).unwrap();
        let permit = typesetter
            .permit(Uuid::now_v7(), Duration::from_secs(30))
            .await
            .unwrap();
        let mut job = Job::new(PROGRAM).input("tree", bytes);
        job.svg_pages = 1;
        typesetter.render(permit, job).await.unwrap();
        if index + 1 == WARM_UP {
            after_warm_up = resident_kb();
        }
    }
    let at_end = resident_kb();
    println!(
        "resident after {WARM_UP} compiles: {after_warm_up} kB; after {COMPILES}: {at_end} kB"
    );

    assert!(
        at_end.saturating_sub(after_warm_up) < GROWTH_LIMIT_KB,
        "{after_warm_up} kB -> {at_end} kB"
    );
}
