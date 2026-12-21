#![cfg(feature = "typeset")]
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use shared_kernel::typeset::{COMPILE_CAP, Job, MAX_INPUT_BYTES, Program, Typesetter};
use uuid::Uuid;

const BENCH_PROGRAM: Program = Program::new(
    "bench_document",
    r#"#let tree = json(bytes(sys.inputs.tree))
#set page(paper: "a4", margin: 25mm)
#set text(size: 10.5pt)
#set par(justify: true, leading: 0.65em)
#for node in tree.body {
  if node.kind == "page_break" {
    pagebreak()
  } else {
    par({
      for run in node.runs {
        if run.kind == "break" { linebreak() } else { text(run.text) }
      }
    })
  }
}
"#,
);

fn limit() -> Duration {
    if cfg!(debug_assertions) {
        COMPILE_CAP * 10
    } else {
        COMPILE_CAP
    }
}

fn status_kb(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with(field))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0)
}

fn text(characters: usize) -> String {
    "colheita armazenagem contrato produtor safra "
        .chars()
        .cycle()
        .take(characters)
        .collect()
}

async fn time(name: &str, body: Value) -> Duration {
    let typesetter = Typesetter::new(2)
        .unwrap()
        .with_compile_cap(Duration::from_secs(600));
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(10))
        .await
        .unwrap();
    let bytes = serde_json::to_vec(&json!({ "body": body })).unwrap();
    let size = bytes.len();
    assert!(size <= MAX_INPUT_BYTES);
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let started = Instant::now();
    let mut job = Job::new(BENCH_PROGRAM).input("tree", bytes);
    job.svg_pages = 10;
    let rendered = typesetter.render(permit, job).await.unwrap();
    let elapsed = started.elapsed();
    println!(
        "{name}: {elapsed:?} for {} pages (10 as SVG), input {size} bytes, VmHWM {} kB",
        rendered.page_count,
        status_kb("VmHWM:")
    );
    elapsed
}

#[tokio::test]
async fn admitted_worst_case_one_paragraph_with_fifteen_hundred_breaks() {
    let mut runs = Vec::new();
    for line in 0..1_500 {
        runs.push(json!({ "kind": "text", "text": format!("linha {line} do contrato") }));
        runs.push(json!({ "kind": "break" }));
    }
    let elapsed = time(
        "1500 breaks in one paragraph",
        json!([{ "kind": "paragraph", "runs": runs }]),
    )
    .await;
    assert!(elapsed < limit(), "{elapsed:?}");
}

#[tokio::test]
async fn admitted_worst_case_seven_hundred_fifty_blocks() {
    let body: Vec<Value> = (0..750)
        .map(|_| json!({ "kind": "paragraph", "runs": [{ "kind": "text", "text": text(66) }] }))
        .collect();
    let elapsed = time("750 blocks", Value::Array(body)).await;
    assert!(elapsed < limit(), "{elapsed:?}");
}

#[tokio::test]
async fn admitted_worst_case_nine_page_breaks_and_fifty_nine_thousand_characters() {
    let mut body = Vec::new();
    for page in 0..10 {
        if page > 0 {
            body.push(json!({ "kind": "page_break" }));
        }
        body.push(
            json!({ "kind": "paragraph", "runs": [{ "kind": "text", "text": text(5_900) }] }),
        );
    }
    let elapsed = time("9 page breaks and 59000 characters", Value::Array(body)).await;
    assert!(elapsed < limit(), "{elapsed:?}");
}
