use std::time::Duration;

use chrono::{FixedOffset, TimeZone};
use typst::World;

use super::world::SandboxWorld;
use super::*;

const TREE_PROGRAM: Program = Program::new(
    "test_tree",
    r#"#let tree = json(bytes(sys.inputs.tree))
#set page(paper: "a4", margin: 25mm)
#for (index, line) in tree.lines.enumerate() {
  if index > 0 { pagebreak() }
  text(line)
}
"#,
);

const PROBE_PROGRAM: Program = Program::new(
    "test_probe",
    r#"#context [#metadata((lang: text.lang, region: text.region, hyphenate: text.hyphenate, font: text.font)) <probe>]
#metadata(json(bytes(sys.inputs.tree))) <probe>
"#,
);

fn tree(lines: &[&str]) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "lines": lines })).unwrap()
}

fn job(lines: &[&str]) -> Job {
    Job::new(TREE_PROGRAM).input("tree", tree(lines))
}

fn issued_at() -> DateTime<FixedOffset> {
    FixedOffset::west_opt(3 * 3600)
        .unwrap()
        .with_ymd_and_hms(2026, 12, 21, 10, 30, 0)
        .unwrap()
}

fn with_pdf(mut job: Job, ident: &str) -> Job {
    job.pdf = Some(PdfMeta {
        ident: ident.to_string(),
        timestamp: issued_at(),
    });
    job
}

async fn render(job: Job) -> Result<Rendered, TypesetError> {
    let typesetter = Typesetter::new(DEFAULT_CONCURRENCY).unwrap();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(10))
        .await?;
    typesetter.render(permit, job).await
}

async fn compile_error_of(source: &'static str) -> TypesetError {
    render(Job::new(Program::new("test_sandbox", source)).input("tree", tree(&["x"])))
        .await
        .unwrap_err()
}

#[test]
fn embeds_the_four_dejavu_sans_faces_and_their_notice() {
    let faces = &fonts::FONTS.faces;
    assert_eq!(faces.len(), 4);
    for face in faces {
        assert_eq!(face.info().family, FAMILY);
    }
    let styles: Vec<String> = faces
        .iter()
        .map(|face| {
            format!(
                "{:?}/{:?}",
                face.info().variant.style,
                face.info().variant.weight
            )
        })
        .collect();
    assert_eq!(
        styles
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    assert!(NOTICE.contains("Bitstream Vera"));
}

#[test]
fn the_world_knows_only_the_embedded_family() {
    let world = SandboxWorld::new("x", FontSet::DejaVuSans.fonts(), Dict::new()).unwrap();

    let families: Vec<&str> = world.book().families().map(|(name, _)| name).collect();

    assert_eq!(families, [FAMILY]);
    assert!(world.font(4).is_none());
}

#[test]
fn the_document_set_adds_the_liberation_faces_after_the_dejavu_ones() {
    let faces = &FontSet::Documents.fonts().faces;
    let families: Vec<&str> = faces
        .iter()
        .map(|face| face.info().family.as_str())
        .collect();
    assert_eq!(families[..4], [FAMILY; 4]);
    assert_eq!(families[4..8], ["Liberation Sans"; 4]);
    assert_eq!(families[8..], ["Liberation Serif"; 4]);
    for (document, dejavu) in faces.iter().zip(&fonts::FONTS.faces) {
        assert!(document.data().as_slice() == dejavu.data().as_slice());
    }
    let notices = include_str!("../../../../THIRD_PARTY_NOTICES.md");
    for notice in [NOTICE, LIBERATION_NOTICE] {
        assert!(notices.contains(notice.trim()));
    }
    assert!(LIBERATION_NOTICE.contains("SIL OPEN FONT LICENSE Version 1.1"));
}

#[test]
fn each_liberation_face_is_the_file_recorded_in_the_notice() {
    use sha2_v0_10::Digest;

    let names = ["LiberationSans", "LiberationSerif"]
        .iter()
        .flat_map(|family| {
            ["Regular", "Bold", "Italic", "BoldItalic"].map(|style| format!("{family}-{style}.ttf"))
        });
    let faces = &FontSet::Documents.fonts().faces[4..];
    assert_eq!(faces.len(), 8);
    for (face, name) in faces.iter().zip(names) {
        let hash: String = sha2_v0_10::Sha256::digest(face.data().as_slice())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert!(
            LIBERATION_NOTICE.contains(&format!("{hash}  {name}\n")),
            "{name}"
        );
    }
}

#[tokio::test]
async fn a_program_with_the_document_set_prints_its_fonts_and_falls_back_to_dejavu() {
    let source = "#text(font: \"Liberation Serif\")[Olá] #text(font: \"Liberation Sans\", weight: \"bold\")[Olá] #text(font: (\"Liberation Sans\", \"DejaVu Sans\"))[⚙]";
    let program = Program::new("test_document_fonts", source).with_fonts(FontSet::Documents);

    let pdf = render(with_pdf(Job::new(program), "id"))
        .await
        .unwrap()
        .pdf
        .unwrap();

    let text = String::from_utf8_lossy(&pdf);
    for font in ["LiberationSerif", "LiberationSans-Bold", "DejaVuSans"] {
        assert!(text.contains(font), "{font}");
    }
}

#[test]
fn coverage_accepts_portuguese_text() {
    assert!(covers(
        "Ação, coração, pão — R$ 1.234,56 “aspas” º ª § ç Ç ã õ é"
    ));
}

#[test]
fn coverage_refuses_an_emoji_and_names_its_offset() {
    assert!(!covers("Soja 🌱"));
    assert_eq!(first_uncovered("Soja 🌱 e milho"), Some(5));
    assert_eq!(first_uncovered("木"), Some(0));
    assert_eq!(first_uncovered("Milho"), None);
}

#[tokio::test]
async fn renders_the_page_count_the_svg_pages_asked_and_a_pdf() {
    let rendered = render(with_pdf(job(&["um", "dois", "três"]), "id-1"))
        .await
        .unwrap();

    assert_eq!(rendered.page_count, 3);
    assert!(rendered.svg_pages.is_empty());
    assert!(rendered.pdf.unwrap().starts_with(b"%PDF-"));

    let mut two = job(&["um", "dois", "três"]);
    two.svg_pages = 2;
    let rendered = render(two).await.unwrap();
    assert_eq!(rendered.svg_pages.len(), 2);
    assert!(rendered.svg_pages[0].starts_with("<svg"));
    assert!(rendered.pdf.is_none());
}

#[tokio::test]
async fn same_inputs_give_the_same_pdf_bytes() {
    let first = render(with_pdf(job(&["Contrato", "Página 2"]), "0193a000-id"))
        .await
        .unwrap();
    let second = render(with_pdf(job(&["Contrato", "Página 2"]), "0193a000-id"))
        .await
        .unwrap();

    assert_eq!(first.pdf, second.pdf);
    assert!(first.pdf.is_some());
}

#[tokio::test]
async fn skips_the_pdf_over_its_page_limit_but_still_counts_the_pages() {
    let mut over = with_pdf(job(&["1", "2", "3"]), "id");
    over.pdf_page_limit = Some(2);

    let rendered = render(over).await.unwrap();

    assert_eq!(rendered.page_count, 3);
    assert!(rendered.pdf.is_none());
}

#[tokio::test]
async fn sets_portuguese_without_hyphenation_in_dejavu_sans_and_reads_inputs_as_bytes() {
    let mut probe = Job::new(PROBE_PROGRAM).input("tree", br##"{"a":"#eval(1)"}"##.to_vec());
    probe.metadata_label = Some("probe");

    let rendered = render(probe).await.unwrap();

    assert_eq!(rendered.metadata.len(), 2);
    let settings = &rendered.metadata[0];
    assert_eq!(settings["lang"], "pt");
    assert_eq!(settings["region"], "BR");
    assert_eq!(settings["hyphenate"], false);
    assert!(settings["font"].to_string().contains("dejavu sans"));
    assert_eq!(rendered.metadata[1], serde_json::json!({ "a": "#eval(1)" }));
}

#[tokio::test]
async fn a_file_import_fails() {
    for source in [
        "#import \"/etc/passwd\"",
        "#include \"/etc/hostname\"",
        "#read(\"/etc/hostname\")",
        "#read(\"../../Cargo.toml\")",
        "#image(\"/usr/share/pixmaps/debian-logo.png\")",
        "#json(\"/main.json\")",
    ] {
        assert!(
            matches!(compile_error_of(source).await, TypesetError::Compile { .. }),
            "{source}"
        );
    }
}

#[tokio::test]
async fn a_url_or_a_package_import_fails() {
    for source in [
        "#import \"@preview/cetz:0.3.0\"",
        "#import \"@local/x:1.0.0\": *",
        "#read(\"https://example.com/x.typ\")",
        "#import \"http://example.com/x.typ\"",
    ] {
        assert!(
            matches!(compile_error_of(source).await, TypesetError::Compile { .. }),
            "{source}"
        );
    }
}

#[test]
fn the_world_refuses_every_file_but_the_program() {
    let world = SandboxWorld::new("#lorem(3)", FontSet::DejaVuSans.fonts(), Dict::new()).unwrap();
    let main = world.main();
    assert!(world.file(main).is_ok());
    assert!(world.source(main).is_ok());

    let project = |path: &str| {
        typst::syntax::RootedPath::new(
            typst::syntax::VirtualRoot::Project,
            typst::syntax::VirtualPath::new(path).unwrap(),
        )
        .intern()
    };
    let package = typst::syntax::RootedPath::new(
        typst::syntax::VirtualRoot::Package("@preview/cetz:0.3.0".parse().unwrap()),
        typst::syntax::VirtualPath::new("/lib.typ").unwrap(),
    )
    .intern();
    for id in [project("/etc/passwd"), project("/x.typ"), package] {
        assert!(world.file(id).is_err());
        assert!(world.source(id).is_err());
    }
}

#[tokio::test]
async fn today_is_unknown_inside_the_sandbox() {
    assert!(matches!(
        compile_error_of("#datetime.today().display()").await,
        TypesetError::Compile { .. }
    ));
}

#[tokio::test]
async fn a_system_font_is_not_used() {
    let source = "#text(font: \"Liberation Serif\")[Olá] #text(font: \"DejaVu Serif\")[Olá] #text(font: \"Noto Sans\")[Olá]";
    let mut job = with_pdf(
        Job::new(Program::new("test_fonts", source)).input("tree", tree(&[])),
        "id",
    );
    job.pdf_page_limit = None;

    let pdf = render(job).await.unwrap().pdf.unwrap();

    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("DejaVuSans"));
    for other in ["Liberation", "DejaVuSerif", "Noto", "Libertinus", "NewCM"] {
        assert!(!text.contains(other), "{other}");
    }
}

#[tokio::test]
async fn a_compile_error_names_the_program_line_and_never_the_input() {
    let error = render(
        Job::new(Program::new(
            "test_error",
            "#let tree = json(bytes(sys.inputs.tree))\n#(tree.secret + 1)\n",
        ))
        .input(
            "tree",
            br#"{"secret":"Fazenda Boa Vista 529.982.247-25"}"#.to_vec(),
        ),
    )
    .await
    .unwrap_err();

    assert!(matches!(error, TypesetError::Compile { line: Some(2), .. }));
    let shown = format!("{error} {error:?}");
    assert!(!shown.contains("Boa Vista") && !shown.contains("529"));
}

#[tokio::test]
async fn a_missing_input_is_a_compile_error() {
    let error = render(Job::new(TREE_PROGRAM)).await.unwrap_err();

    assert!(matches!(error, TypesetError::Compile { .. }));
}

#[tokio::test]
async fn one_render_at_a_time_per_company() {
    let typesetter = Typesetter::new(2).unwrap();
    let company = Uuid::now_v7();

    let first = typesetter
        .permit(company, Duration::from_millis(50))
        .await
        .unwrap();

    assert!(matches!(
        typesetter.permit(company, Duration::from_millis(50)).await,
        Err(TypesetError::Busy)
    ));
    let other = typesetter
        .permit(Uuid::now_v7(), Duration::from_millis(50))
        .await
        .unwrap();
    assert!(matches!(
        typesetter
            .permit(Uuid::now_v7(), Duration::from_millis(50))
            .await,
        Err(TypesetError::Busy)
    ));

    drop(first);
    let again = typesetter
        .permit(company, Duration::from_millis(50))
        .await
        .unwrap();
    drop((again, other));
    assert_eq!(typesetter.available_slots(), 2);
    assert!(typesetter.companies.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_waiting_company_gets_its_turn_when_the_first_render_ends() {
    let typesetter = Typesetter::new(2).unwrap();
    let company = Uuid::now_v7();
    let first = typesetter
        .permit(company, Duration::from_secs(1))
        .await
        .unwrap();

    let waiting = {
        let typesetter = typesetter.clone();
        tokio::spawn(async move { typesetter.permit(company, Duration::from_secs(5)).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(first);

    assert!(waiting.await.unwrap().is_ok());
}

#[tokio::test]
async fn the_permit_is_released_after_an_abandoned_compile() {
    let typesetter = Typesetter::new(1)
        .unwrap()
        .with_compile_cap(Duration::from_millis(1));
    let company = Uuid::now_v7();
    let permit = typesetter
        .permit(company, Duration::from_secs(1))
        .await
        .unwrap();
    let pages: Vec<String> = (0..300).map(|page| format!("página {page}")).collect();
    let lines: Vec<&str> = pages.iter().map(String::as_str).collect();

    let kept = Arc::new(());
    let permit = permit.keeping(Arc::clone(&kept));

    let outcome = typesetter.render(permit, job(&lines)).await;

    assert_eq!(outcome, Err(TypesetError::Abandoned));
    assert_eq!(Arc::strong_count(&kept), 2);
    assert!(
        typesetter
            .permit(Uuid::now_v7(), Duration::from_secs(120))
            .await
            .is_ok()
    );
    assert_eq!(typesetter.available_slots(), 1);
    assert_eq!(Arc::strong_count(&kept), 1);
}

#[tokio::test]
async fn a_panic_while_rendering_answers_an_error_and_releases_the_permit() {
    let typesetter = Typesetter::new(1).unwrap();
    let company = Uuid::now_v7();
    let permit = typesetter
        .permit(company, Duration::from_secs(1))
        .await
        .unwrap();

    let outcome: Result<(), TypesetError> = typesetter
        .run(permit, "test_panic", || panic!("shaping failed"))
        .await;

    assert_eq!(outcome, Err(TypesetError::Panicked));
    assert_eq!(typesetter.available_slots(), 1);
    assert!(
        typesetter
            .permit(company, Duration::from_millis(50))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn inputs_over_the_size_limit_are_refused_before_compiling() {
    let typesetter = Typesetter::new(1).unwrap();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(1))
        .await
        .unwrap();
    let job = Job::new(TREE_PROGRAM)
        .input("tree", vec![b' '; MAX_INPUT_BYTES / 2])
        .input("more", vec![b' '; MAX_INPUT_BYTES / 2 + 1]);

    assert_eq!(
        typesetter.render(permit, job).await,
        Err(TypesetError::TooLarge)
    );
    assert_eq!(typesetter.available_slots(), 1);
}

#[tokio::test]
async fn inputs_at_the_size_limit_reach_the_compiler() {
    let mut padded = tree(&["um"]);
    padded.resize(MAX_INPUT_BYTES, b' ');

    let rendered = render(Job::new(TREE_PROGRAM).input("tree", padded))
        .await
        .unwrap();

    assert_eq!(rendered.page_count, 1);
}

#[tokio::test]
async fn parallel_work_inside_a_render_stays_in_the_typeset_pool() {
    use rayon::prelude::*;

    let typesetter = Typesetter::new(2).unwrap();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(1))
        .await
        .unwrap();

    let (threads, names) = typesetter
        .run(permit, "test_pool", || {
            let names: std::collections::BTreeSet<String> = (0..10_000)
                .into_par_iter()
                .map(|_| std::thread::current().name().unwrap_or("").to_string())
                .collect();
            Ok((rayon::current_num_threads(), names))
        })
        .await
        .unwrap();

    assert_eq!(threads, 2);
    assert!(!names.is_empty() && names.len() <= 2);
    assert!(
        names.iter().all(|name| name.starts_with("typeset-")),
        "{names:?}"
    );
}

#[tokio::test]
async fn a_multi_page_document_renders_inside_the_pool() {
    let pages: Vec<String> = (0..40).map(|page| format!("página {page}")).collect();
    let lines: Vec<&str> = pages.iter().map(String::as_str).collect();
    let mut many = with_pdf(job(&lines), "id");
    many.svg_pages = 40;

    let rendered = render(many).await.unwrap();

    assert_eq!(rendered.page_count, 40);
    assert_eq!(rendered.svg_pages.len(), 40);
}

#[test]
fn a_program_with_only_text_and_layout_is_safe() {
    assert_program_is_safe(&TREE_PROGRAM);
    assert!(program_hazards(&Program::new("raw_plain", "#raw(\"x\", lang: \"txt\")")).is_empty());
}

#[test]
fn every_forbidden_call_is_named() {
    for (source, hazard) in [
        ("#eval(\"1\")", "eval"),
        ("#plugin(\"x.wasm\")", "plugin"),
        ("#bibliography(\"x.bib\")", "bibliography"),
        ("#cite(<x>)", "cite"),
        ("#read(\"x\")", "read"),
        ("#image(\"x.png\")", "image"),
        ("#xml(\"x.xml\")", "xml"),
        ("#yaml(\"x.yml\")", "yaml"),
        ("#include \"x.typ\"", "include"),
        ("#import \"x.typ\"", "#import"),
        ("#raw(\"x\", syntaxes: \"x.sublime-syntax\")", "raw("),
        ("#raw(\"x\", theme: \"x.tmTheme\")", "raw("),
    ] {
        assert_eq!(
            program_hazards(&Program::new("hazard", source)),
            [hazard],
            "{source}"
        );
    }
}

#[test]
#[should_panic(expected = "the typeset program unsafe uses [\"eval\"]")]
fn asserting_an_unsafe_program_panics_with_its_hazards() {
    assert_program_is_safe(&Program::new("unsafe", "#eval(sys.inputs.x)"));
}

#[test]
fn a_forbidden_name_is_caught_without_its_parenthesis() {
    for (source, hazard) in [
        ("#let e = eval\n#e(sys.inputs.x)", "eval"),
        ("#let load = read", "read"),
        ("#let p = plugin", "plugin"),
        ("#(xml)", "xml"),
        ("#let b = bibliography", "bibliography"),
    ] {
        assert_eq!(
            program_hazards(&Program::new("bare", source)),
            [hazard],
            "{source}"
        );
    }
}

#[test]
fn a_forbidden_name_inside_a_longer_identifier_is_allowed() {
    for source in [
        "#let thread = 1",
        "#let reader-name = 2",
        "#let evaluate_total = 3",
        "#let my_image = 4",
        "#let yaml-like = 5",
    ] {
        assert!(
            program_hazards(&Program::new("longer", source)).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn render_png_draws_each_page_at_the_asked_resolution() {
    let pages = testing::render_png(job(&["um", "dois"]), 1.0).unwrap();

    assert_eq!(pages.len(), 2);
    for png in &pages {
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!((width, height), (595, 842));
    }
}

#[test]
fn render_png_answers_a_compile_error() {
    assert!(matches!(
        testing::render_png(Job::new(TREE_PROGRAM), 1.0),
        Err(TypesetError::Compile { .. })
    ));
}

#[test]
fn page_texts_returns_each_page_text_in_reading_order_with_its_footer() {
    let program = Program::new(
        "test_texts",
        r#"#let tree = json(bytes(sys.inputs.tree))
#set page(paper: "a4", margin: 25mm, footer: context [Nº 0001 #h(1fr) Página #counter(page).display() de #counter(page).final().first()])
#for (index, line) in tree.lines.enumerate() {
  if index > 0 { pagebreak() }
  [= Título #index]
  par(text(line))
}
"#,
    );

    let texts = testing::page_texts(Job::new(program).input(
        "tree",
        tree(&["Primeira cláusula do contrato.", "Segunda cláusula."]),
    ))
    .unwrap();

    assert_eq!(texts.len(), 2);
    let first: Vec<&str> = texts[0].lines().collect();
    assert_eq!(
        first,
        [
            "Título 0",
            "Primeira cláusula do contrato.",
            "Nº 0001 Página 1 de 2"
        ]
    );
    assert!(texts[1].starts_with("Título 1\nSegunda cláusula."));
    assert!(texts[1].ends_with("Nº 0001 Página 2 de 2"));
}

#[test]
fn page_texts_answers_a_compile_error() {
    assert!(matches!(
        testing::page_texts(Job::new(TREE_PROGRAM)),
        Err(TypesetError::Compile { .. })
    ));
}

#[test]
fn the_prelude_and_the_order_of_the_faces_are_frozen() {
    assert_eq!(
        super::world::prelude(),
        "#set text(font: \"DejaVu Sans\", lang: \"pt\", region: \"BR\", hyphenate: false)\n"
    );
    let files: [&[u8]; 4] = [
        include_bytes!("fonts/DejaVuSans.ttf"),
        include_bytes!("fonts/DejaVuSans-Bold.ttf"),
        include_bytes!("fonts/DejaVuSans-Oblique.ttf"),
        include_bytes!("fonts/DejaVuSans-BoldOblique.ttf"),
    ];
    let faces = &super::fonts::FONTS.faces;
    assert_eq!(faces.len(), files.len());
    for (index, (face, file)) in faces.iter().zip(files).enumerate() {
        assert!(face.data().as_slice() == file, "face {index}");
    }
}

fn file() -> StoredImage {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(3, 2)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    StoredImage::preview(PrintFormat::Png, png.into_inner().into()).unwrap()
}

fn drawing(rest: &str) -> Program {
    let source = format!("{FILE_LINE}\n{rest}");
    Program::new("test_files", Box::leak(source.into_boxed_str())).drawing_files()
}

const EVERY_FILE: &str = "#for file in sys.inputs.files { picture(file, 3mm, 2mm) }";

#[test]
fn only_the_permitted_line_of_a_permitted_program_may_draw() {
    assert!(program_hazards(&drawing(EVERY_FILE)).is_empty());
    let other_program = Program::new("unpermitted", drawing(EVERY_FILE).source);
    assert_eq!(program_hazards(&other_program), ["image"]);
    for rest in [
        FILE_LINE,
        "#image(sys.inputs.files.at(0).data)",
        "#let draw = image",
    ] {
        assert_eq!(program_hazards(&drawing(rest)), ["image"], "{rest}");
    }
    let changed = FILE_LINE.replace("\"jpg\"", "\"svg\"");
    let changed = Program::new("changed", Box::leak(changed.into_boxed_str())).drawing_files();
    assert_eq!(program_hazards(&changed), ["image"]);
}

#[tokio::test]
async fn the_permitted_line_draws_no_other_type_and_opens_no_path() {
    for data in [
        r#"bytes("<svg xmlns='http://www.w3.org/2000/svg' width='1' height='1'/>")"#,
        r#"bytes("%PDF-1.7")"#,
        r#"bytes("GIF89a")"#,
        r#""/etc/hostname""#,
        r#""a.png""#,
    ] {
        for png in ["true", "false"] {
            let program = drawing(&format!("#picture((data: {data}, png: {png}), 3mm, 2mm)"));
            let error = render(Job::new(program)).await.unwrap_err();
            assert!(
                matches!(error, TypesetError::Compile { .. }),
                "{data} {error:?}"
            );
        }
    }
}

#[tokio::test]
async fn files_reach_only_the_programs_that_draw_them_and_print_the_same_bytes() {
    let mut other = job(&["x"]);
    other.files = vec![file()];
    assert_eq!(render(other).await.unwrap_err(), TypesetError::Sandbox);

    let issue = async || {
        let mut job = with_pdf(Job::new(drawing(EVERY_FILE)), "files");
        job.files = vec![file(); MAX_FILES];
        render(job).await.unwrap().pdf
    };
    let first = issue().await;
    assert!(first.is_some());
    assert_eq!(first, issue().await);
}

#[tokio::test]
async fn more_files_than_the_allowance_are_too_large() {
    let mut many = Job::new(drawing(EVERY_FILE));
    many.files = vec![file(); MAX_FILES + 1];
    assert_eq!(render(many).await.unwrap_err(), TypesetError::TooLarge);
}
