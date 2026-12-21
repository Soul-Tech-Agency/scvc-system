#![cfg(feature = "typeset")]
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use shared_kernel::typeset::{COMPILE_CAP, Job, Program, Typesetter};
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

fn resident_kb(field: &str) -> u64 {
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

async fn time(name: &str, body: Value) -> Duration {
    let typesetter = Typesetter::new(2).with_compile_cap(Duration::from_secs(600));
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(10))
        .await
        .unwrap();
    let bytes = serde_json::to_vec(&json!({ "body": body })).unwrap();
    let size = bytes.len();
    let started = Instant::now();
    let rendered = typesetter
        .render(permit, Job::new(BENCH_PROGRAM).input("tree", bytes))
        .await
        .unwrap();
    let elapsed = started.elapsed();
    println!(
        "{name}: {elapsed:?} for {} pages, input {size} bytes, VmRSS {} kB, VmHWM {} kB",
        rendered.page_count,
        resident_kb("VmRSS:"),
        resident_kb("VmHWM:")
    );
    elapsed
}

#[tokio::test]
#[ignore = "worst-case timings: run with --release -- --ignored --nocapture"]
async fn worst_case_one_thousand_page_breaks() {
    let body: Vec<Value> = (0..1_000)
        .map(|_| json!({ "kind": "page_break" }))
        .collect();
    let elapsed = time("1000 page breaks", Value::Array(body)).await;
    assert!(elapsed < COMPILE_CAP, "{elapsed:?}");
}

#[tokio::test]
#[ignore = "worst-case timings: run with --release -- --ignored --nocapture"]
async fn worst_case_one_justified_paragraph_of_fifty_thousand_characters() {
    let words = "colheita armazenagem contrato produtor safra ";
    let text: String = words.chars().cycle().take(50_000).collect();
    let body = json!([{ "kind": "paragraph", "runs": [{ "kind": "text", "text": text }] }]);
    let elapsed = time("50000-character justified paragraph", body).await;
    assert!(elapsed < COMPILE_CAP, "{elapsed:?}");
}

#[tokio::test]
#[ignore = "worst-case timings: run with --release -- --ignored --nocapture"]
async fn worst_case_three_hundred_chips_of_a_value_with_one_thousand_line_feeds() {
    let mut runs = Vec::new();
    for _ in 0..300 {
        for _ in 0..1_000 {
            runs.push(json!({ "kind": "text", "text": "a" }));
            runs.push(json!({ "kind": "break" }));
        }
    }
    let body = json!([{ "kind": "paragraph", "runs": runs }]);
    let elapsed = time("300 chips x (1000 chars + 1000 line feeds)", body).await;
    assert!(elapsed < COMPILE_CAP, "{elapsed:?}");
}
