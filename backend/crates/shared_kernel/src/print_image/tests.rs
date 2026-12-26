use image::{
    ExtendedColorType, GrayImage, ImageBuffer, ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage,
};

use super::*;

const UNSUPPORTED: &str = "Envie a imagem em PNG ou JPG.";
const UNREADABLE: &str = "Não foi possível ler esta imagem.";
const TOO_MANY_PIXELS: &str = "A imagem deve ter no máximo 4096 × 4096 pixels.";
const HIDDEN: &[u8] = b"HIDDEN-PLACE";

fn png(image: impl Into<DynamicImage>) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .into()
        .write_with_encoder(PngEncoder::new(&mut bytes))
        .unwrap();
    bytes
}

fn jpeg(image: impl Into<DynamicImage>) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .into()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .unwrap();
    bytes
}

fn made(file: &[u8], purpose: ImagePurpose) -> PrintImage {
    convert(file, purpose).unwrap_or_else(|error| panic!("{error:?}"))
}

fn refusal(file: &[u8], purpose: ImagePurpose) -> String {
    match convert(file, purpose).err() {
        Some(DomainError::Invalid {
            field: "file",
            message,
        }) => message,
        other => panic!("{other:?}"),
    }
}

fn read(file: &PrintFile, format: PrintFormat) -> DynamicImage {
    let format = match format {
        PrintFormat::Png => image::ImageFormat::Png,
        PrintFormat::Jpeg => image::ImageFormat::Jpeg,
    };
    let image = image::load_from_memory_with_format(file.bytes(), format).unwrap();
    assert_eq!(
        (image.width(), image.height()),
        (file.width(), file.height())
    );
    image
}

fn size(file: &PrintFile) -> (u32, u32) {
    (file.width(), file.height())
}

fn noise(side: u32) -> RgbaImage {
    let mut state = 7_u32;
    RgbaImage::from_fn(side, side, |_, _| {
        Rgba(std::array::from_fn(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        }))
    })
}

fn has(bytes: &[u8], marker: &[u8]) -> bool {
    bytes.windows(marker.len()).any(|window| window == marker)
}

fn tiff_turned_right() -> Vec<u8> {
    let mut tiff = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
    tiff.extend_from_slice(HIDDEN);
    tiff
}

fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len() + 2).unwrap().to_be_bytes();
    [&[0xFF, marker], &length[..], data].concat()
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let named = [name.as_slice(), data].concat();
    let length = u32::try_from(data.len()).unwrap().to_be_bytes();
    [&length[..], &named, &crc(&named).to_be_bytes()].concat()
}

fn jpeg_segments(bytes: &[u8]) -> Vec<u8> {
    let mut markers = Vec::new();
    let mut at = 2;
    loop {
        assert_eq!(bytes[at], 0xFF);
        markers.push(bytes[at + 1]);
        if bytes[at + 1] == 0xDA {
            return markers;
        }
        at += 2 + usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
    }
}

fn png_chunks(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = PNG_SIGNATURE.len();
    while at < bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        names.push(String::from_utf8(bytes[at + 4..at + 8].to_vec()).unwrap());
        at += length + 12;
    }
    names.dedup();
    names
}

fn jpeg_with_everything() -> Vec<u8> {
    let mut encoded = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut encoded, 90);
    encoder
        .set_icc_profile([HIDDEN, b"-profile"].concat())
        .unwrap();
    encoder
        .write_image(
            RgbImage::new(64, 32).as_raw(),
            64,
            32,
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    [
        &encoded[..2],
        &segment(
            0xE1,
            &[b"Exif\0\0".as_slice(), &tiff_turned_right()].concat(),
        ),
        &segment(
            0xE1,
            &[b"http://ns.adobe.com/xap/1.0/\0".as_slice(), HIDDEN].concat(),
        ),
        &segment(0xED, &[b"Photoshop 3.0\0".as_slice(), HIDDEN].concat()),
        &segment(0xFE, HIDDEN),
        &encoded[2..],
        HIDDEN,
        b"PK\x03\x04",
    ]
    .concat()
}

fn png_with_everything(pixel: Rgba<u8>) -> Vec<u8> {
    let mut encoded = Vec::new();
    let mut encoder = PngEncoder::new(&mut encoded);
    encoder
        .set_icc_profile([HIDDEN, b"-profile"].concat())
        .unwrap();
    encoder
        .write_image(
            RgbaImage::from_pixel(64, 32, pixel).as_raw(),
            64,
            32,
            ExtendedColorType::Rgba8,
        )
        .unwrap();
    let after_header = PNG_SIGNATURE.len() + 25;
    [
        &encoded[..after_header],
        &chunk(b"eXIf", &tiff_turned_right()),
        &chunk(b"tEXt", &[b"Comment\0".as_slice(), HIDDEN].concat()),
        &chunk(
            b"iTXt",
            &[b"XML:com.adobe.xmp\0\0\0\0\0".as_slice(), HIDDEN].concat(),
        ),
        &chunk(b"tIME", &[7, 0xEA, 12, 25, 10, 0, 0]),
        &chunk(b"prVt", HIDDEN),
        &encoded[after_header..],
        HIDDEN,
        b"PK\x03\x04",
    ]
    .concat()
}

#[test]
fn a_file_that_is_not_a_png_or_a_jpeg_is_refused_whatever_it_says() {
    for file in [
        b"".as_slice(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        b"GIF89a\x01\0\x01\0",
        b"RIFF\x24\0\0\0WEBPVP8 ",
        b"%PDF-1.7\n",
        b"II*\0\x08\0\0\0",
        b"\xFF\xD8",
        &[b" ".as_slice(), PNG_SIGNATURE].concat(),
    ] {
        assert_eq!(refusal(file, ImagePurpose::Image), UNSUPPORTED);
    }
}

#[test]
fn a_file_with_only_the_signature_of_an_image_is_refused() {
    let mut cut = png(RgbImage::new(64, 64));
    cut.truncate(45);

    for file in [
        [PNG_SIGNATURE, b"<svg/>"].concat(),
        [JPEG_SIGNATURE, b"%PDF-1.7\n"].concat(),
        cut,
    ] {
        assert_eq!(refusal(&file, ImagePurpose::Image), UNREADABLE);
    }
}

#[test]
fn a_side_above_4096_px_is_refused_from_the_header() {
    let mut cut = png(RgbImage::new(4_097, 1));
    let data = cut.windows(4).position(|name| name == b"IDAT").unwrap();
    cut.truncate(data + 4);
    let mut huge = jpeg(RgbImage::new(8, 8));
    let frame = huge.windows(2).position(|at| at == [0xFF, 0xC0]).unwrap();
    huge[frame + 5..frame + 9].fill(0xFF);

    for file in [cut, huge, jpeg(RgbImage::new(1, 4_097))] {
        assert_eq!(refusal(&file, ImagePurpose::Image), TOO_MANY_PIXELS);
    }
    for file in [png(RgbImage::new(4_096, 1)), jpeg(RgbImage::new(1, 4_096))] {
        assert!(convert(&file, ImagePurpose::Image).is_ok());
    }
}

#[test]
fn an_image_takes_5_mb_and_a_logo_1_mb() {
    let padded = |bytes: usize| {
        let mut file = png(RgbImage::new(8, 8));
        file.resize(bytes, 0);
        file
    };

    for (purpose, limit, message) in [
        (
            ImagePurpose::Image,
            5 * 1024 * 1024,
            "A imagem deve ter no máximo 5 MB.",
        ),
        (
            ImagePurpose::Logo,
            1024 * 1024,
            "O logotipo deve ter no máximo 1 MB.",
        ),
    ] {
        assert!(convert(&padded(limit), purpose).is_ok());
        assert_eq!(refusal(&padded(limit + 1), purpose), message);
    }
}

#[test]
fn a_jpeg_loses_everything_but_its_pixels_and_keeps_its_orientation() {
    let sent = jpeg_with_everything();
    assert!(has(&sent, HIDDEN));

    for purpose in [ImagePurpose::Image, ImagePurpose::Logo] {
        let image = made(&sent, purpose);

        assert_eq!(image.format(), PrintFormat::Jpeg);
        for file in [image.print(), image.preview()] {
            assert_eq!(size(file), (32, 64));
            assert!(!has(file.bytes(), HIDDEN));
            assert!(file.bytes().ends_with(&[0xFF, 0xD9]));
            for marker in jpeg_segments(file.bytes()) {
                assert!(
                    matches!(marker, 0xE0 | 0xDB | 0xC0 | 0xC4 | 0xDA),
                    "{marker:X}"
                );
            }
        }
    }
}

#[test]
fn a_png_loses_everything_but_its_pixels_and_keeps_its_orientation() {
    let sent = png_with_everything(Rgba([10, 20, 30, 128]));
    assert!(png_chunks(&sent[..sent.len() - HIDDEN.len() - 4]).contains(&"iCCP".to_string()));

    for purpose in [ImagePurpose::Image, ImagePurpose::Logo] {
        let image = made(&sent, purpose);

        assert_eq!(image.format(), PrintFormat::Png);
        for file in [image.print(), image.preview()] {
            assert_eq!(size(file), (32, 64));
            assert!(!has(file.bytes(), HIDDEN));
            assert_eq!(png_chunks(file.bytes()), ["IHDR", "IDAT", "IEND"]);
        }
    }
    let opaque = made(
        &png_with_everything(Rgba([10, 20, 30, 255])),
        ImagePurpose::Image,
    );
    assert!(!has(opaque.print().bytes(), HIDDEN));
}

#[test]
fn only_an_image_with_transparency_stays_a_png() {
    let opaque = RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]));
    let mut clear = opaque.clone();
    clear.put_pixel(3, 3, Rgba([0, 0, 0, 0]));

    for (sent, format) in [
        (png(opaque), PrintFormat::Jpeg),
        (png(clear), PrintFormat::Png),
        (png(RgbImage::new(8, 8)), PrintFormat::Jpeg),
        (jpeg(RgbImage::new(8, 8)), PrintFormat::Jpeg),
    ] {
        assert_eq!(made(&sent, ImagePurpose::Image).format(), format);
    }
}

#[test]
fn the_files_have_8_bits_in_gray_rgb_or_rgba() {
    let color = |file: Vec<u8>| {
        let image = made(&file, ImagePurpose::Image);
        assert_eq!(
            read(image.print(), image.format()).color(),
            read(image.preview(), image.format()).color()
        );
        read(image.print(), image.format()).color()
    };

    assert_eq!(color(png(GrayImage::new(8, 8))), image::ColorType::L8);
    assert_eq!(
        color(png(DynamicImage::ImageRgb16(ImageBuffer::from_pixel(
            8,
            8,
            Rgb([60_000_u16, 0, 0])
        )))),
        image::ColorType::Rgb8
    );
    assert_eq!(
        color(png(DynamicImage::ImageRgba16(ImageBuffer::from_pixel(
            8,
            8,
            Rgba([60_000_u16, 0, 0, 30_000])
        )))),
        image::ColorType::Rgba8
    );
}

#[test]
fn a_large_image_is_reduced_to_1600_px_a_logo_to_600_px_and_the_preview_to_400_px() {
    let sent = jpeg(RgbImage::new(4_000, 2_000));

    for (purpose, kept) in [
        (ImagePurpose::Image, (1_600, 800)),
        (ImagePurpose::Logo, (600, 300)),
    ] {
        let image = made(&sent, purpose);
        assert_eq!(size(image.print()), kept);
        assert_eq!(size(image.preview()), (400, 200));
        read(image.print(), image.format());
        read(image.preview(), image.format());
    }
    let small = made(&png(RgbImage::new(100, 50)), ImagePurpose::Logo);
    assert_eq!(size(small.print()), (100, 50));
    assert_eq!(size(small.preview()), (100, 50));
}

#[test]
fn an_image_that_compresses_badly_is_reduced_until_it_fits() {
    let noise = DynamicImage::ImageRgba8(noise(1_100));
    assert!(encode(&noise, PrintFormat::Png).unwrap().len() > PRINT_BYTES);

    let image = made(&png(noise), ImagePurpose::Image);

    assert!(image.print().bytes().len() <= PRINT_BYTES);
    assert!(image.print().width() < 1_100);
    assert!(image.preview().bytes().len() <= PREVIEW_BYTES);
}

#[test]
fn an_image_still_too_large_after_four_reductions_is_refused() {
    let image = DynamicImage::ImageRgba8(noise(64));

    assert!(matches!(
        file_within(image, PrintFormat::Png, 100).err(),
        Some(DomainError::Invalid { field: "file", message })
            if message == "A imagem continua acima de 1 MB depois de reduzida. Envie uma imagem mais simples."
    ));
}

#[test]
fn the_same_file_gives_the_same_bytes() {
    let sent = png(noise(500));
    let (first, second) = (
        made(&sent, ImagePurpose::Logo),
        made(&sent, ImagePurpose::Logo),
    );

    assert_eq!(first.print().bytes(), second.print().bytes());
    assert_eq!(first.preview().bytes(), second.preview().bytes());
}

#[test]
fn a_purpose_keeps_its_name() {
    for purpose in [ImagePurpose::Logo, ImagePurpose::Image] {
        assert_eq!(ImagePurpose::parse(purpose.as_str()), Some(purpose));
    }
    assert_eq!(ImagePurpose::parse("photo"), None);
}

#[tokio::test]
async fn a_conversion_over_the_time_limit_is_busy_and_keeps_the_gate_until_it_ends() {
    static GATE: Semaphore = Semaphore::const_new(1);
    assert_eq!(DECODES.available_permits(), GATE.available_permits());
    let (release, released) = std::sync::mpsc::channel::<()>();
    let limit = Duration::from_millis(50);

    let running = gated(&GATE, limit, move || released.recv().is_ok()).await;
    let waiting = gated(&GATE, limit, || true).await;

    for refused in [running, waiting] {
        assert!(matches!(
            refused,
            Err(UseCaseError::Detailed(detailed)) if detailed.code == "busy"
        ));
    }
    assert_eq!(GATE.available_permits(), 0);
    release.send(()).unwrap();
    assert!(gated(&GATE, Duration::from_secs(5), || true).await.unwrap());
}

#[tokio::test]
async fn an_image_sent_becomes_its_two_files() {
    let image = print_image(png(RgbImage::new(20, 10)).into(), ImagePurpose::Image)
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert_eq!(size(image.print()), (20, 10));
}

#[test]
fn a_stored_image_is_only_the_recorded_file_of_its_format_and_size() {
    let made = made(&png(noise(900)), ImagePurpose::Image);
    let (format, print, preview) = (made.format(), made.print().bytes(), made.preview().bytes());
    let hash = Sha256::digest(print);

    let stored = StoredImage::print(format, print.clone(), &hash).unwrap();
    assert_eq!((stored.format(), stored.bytes()), (format, print));
    assert!(StoredImage::preview(format, preview.clone()).is_some());

    assert!(StoredImage::print(format, print.clone(), &[7; 32]).is_none());
    assert!(StoredImage::preview(format, print.clone()).is_none());
    let large = Bytes::from(png(RgbImage::new(1_601, 1)));
    assert!(StoredImage::print(PrintFormat::Png, large.clone(), &Sha256::digest(&large)).is_none());
}

#[test]
fn a_stored_image_is_never_a_file_of_another_type() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>";
    for file in [svg, "%PDF-1.7\n", "GIF89a\x01\0\x01\0", "/etc/hostname", ""] {
        let bytes = Bytes::from_static(file.as_bytes());
        for format in [PrintFormat::Png, PrintFormat::Jpeg] {
            assert!(StoredImage::preview(format, bytes.clone()).is_none());
            assert!(StoredImage::print(format, bytes.clone(), &Sha256::digest(&bytes)).is_none());
        }
    }
}

#[cfg(target_os = "linux")]
mod memory {
    use super::*;

    const FILE: &str = "PRINT_IMAGE_FILE";
    const LIMIT_KB: u64 = 250 * 1_000_000 / 1_024;

    fn progressive_jpeg(components: u8) -> Vec<u8> {
        let blocks = (MAX_SIDE / 8 * MAX_SIDE / 8) as usize;
        let side = u16::try_from(MAX_SIDE).unwrap().to_be_bytes();
        let quantization = [[0].as_slice(), &[1; 64]].concat();
        let huffman = [[0, 1].as_slice(), &[0; 15], &[0]].concat();
        let sampling: Vec<u8> = (1..=components).flat_map(|id| [id, 0x11, 0]).collect();
        let tables: Vec<u8> = (1..=components).flat_map(|id| [id, 0]).collect();
        let frame = [[8].as_slice(), &side, &side, &[components], &sampling].concat();
        let scan = [[components].as_slice(), &tables, &[0, 0, 0]].concat();
        [
            [0xFF, 0xD8].as_slice(),
            &segment(0xDB, &quantization),
            &segment(0xC2, &frame),
            &segment(0xC4, &huffman),
            &segment(0xDA, &scan),
            &vec![0; blocks * usize::from(components) / 8],
            &[0xFF, 0xD9],
        ]
        .concat()
    }

    #[test]
    fn the_largest_image_takes_less_than_250_mb() {
        let flat = RgbImage::from_pixel(MAX_SIDE, MAX_SIDE, Rgb([31, 107, 58]));
        let deep = DynamicImage::ImageRgba16(ImageBuffer::from_pixel(
            MAX_SIDE,
            MAX_SIDE,
            Rgba([1_u16, 2, 3, 40_000]),
        ));
        for (name, file) in [
            ("progressive", progressive_jpeg(3)),
            ("four-components", progressive_jpeg(4)),
            ("flat", png(flat)),
            ("16-bits", png(deep)),
        ] {
            assert!(file.len() <= ImagePurpose::LARGEST_UPLOAD, "{name}");
            let path =
                std::env::temp_dir().join(format!("print-image-{}-{name}", std::process::id()));
            std::fs::write(&path, &file).unwrap();
            let run = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--ignored", "--nocapture"])
                .arg("print_image::tests::memory::one_image_in_a_process_of_its_own")
                .env(FILE, &path)
                .output()
                .unwrap();
            std::fs::remove_file(&path).unwrap();

            let output = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success(), "{name}: {output}");
            let peak: u64 = output
                .lines()
                .find_map(|line| line.split_once("VmHWM:"))
                .and_then(|(_, value)| value.split_whitespace().next()?.parse().ok())
                .unwrap_or_else(|| panic!("{name}: {output}"));
            println!("{name}: {peak} kB");
            assert!(peak < LIMIT_KB, "{name}: {peak} kB");
        }
    }

    #[test]
    #[ignore = "run by the_largest_image_takes_less_than_250_mb"]
    fn one_image_in_a_process_of_its_own() {
        let Ok(path) = std::env::var(FILE) else {
            return;
        };
        let image = made(&std::fs::read(path).unwrap(), ImagePurpose::Image);
        assert_eq!(size(image.print()), (1_600, 1_600));

        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        println!(
            "{}",
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .unwrap()
        );
    }
}
