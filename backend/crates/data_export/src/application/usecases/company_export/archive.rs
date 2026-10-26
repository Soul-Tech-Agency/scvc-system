use std::cell::Cell;
use std::io::{self, Write};
use std::rc::Rc;

use bytes::Bytes;
use chrono::{DateTime, Datelike, Timelike, Utc};
use chrono_tz::America::Sao_Paulo;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::export::{ExportContent, ExportEntry};
use shared_kernel::storage::ByteStream;
use shared_kernel::{RepositoryError, UseCaseError};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use zip::result::ZipError;
use zip::write::{SimpleFileOptions, StreamWriter};
use zip::{CompressionMethod, ZipWriter};

const CHUNK_SIZE: usize = 1024 * 1024;
const ENTRY_BUFFER: usize = 4;
const CHUNK_BUFFER: usize = 4;

pub enum Command {
    Entry(ExportEntry),
    File {
        path: String,
        size_bytes: Option<u64>,
    },
    Chunk(Bytes),
    Finish,
}

enum Chunk {
    Data(Bytes),
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenArchive {
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug)]
pub enum Halt {
    Closed,
    Failed(UseCaseError),
}

pub struct Archive {
    pub entries: mpsc::Sender<Command>,
    pub body: ByteStream,
    pub writer: JoinHandle<Result<WrittenArchive, Halt>>,
}

impl Archive {
    pub fn start(modified_at: DateTime<Utc>) -> Self {
        let (entries, entries_received) = mpsc::channel(ENTRY_BUFFER);
        let (chunks, chunks_received) = mpsc::channel(CHUNK_BUFFER);
        let modified = zip_time(modified_at);
        let writer = tokio::task::spawn_blocking(move || write(entries_received, chunks, modified));

        Self {
            entries,
            body: body(chunks_received),
            writer,
        }
    }
}

pub fn unexpected(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(source.into()))
}

fn zip_time(at: DateTime<Utc>) -> zip::DateTime {
    let local = at.with_timezone(&Sao_Paulo);
    u16::try_from(local.year())
        .ok()
        .and_then(|year| {
            zip::DateTime::from_date_and_time(
                year,
                u8::try_from(local.month()).ok()?,
                u8::try_from(local.day()).ok()?,
                u8::try_from(local.hour()).ok()?,
                u8::try_from(local.minute()).ok()?,
                u8::try_from(local.second()).ok()?,
            )
            .ok()
        })
        .unwrap_or_default()
}

fn options(modified: zip::DateTime, size_bytes: Option<u64>) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(modified)
        .large_file(size_bytes.is_none_or(|size| u32::try_from(size).is_err()))
}

fn write(
    entries: mpsc::Receiver<Command>,
    chunks: mpsc::Sender<Chunk>,
    modified: zip::DateTime,
) -> Result<WrittenArchive, Halt> {
    let discarding = Rc::new(Cell::new(false));
    let mut zip = ZipWriter::new_stream(ChunkSink::new(chunks, Rc::clone(&discarding)));
    if let Err(halt) = fill(&mut zip, entries, modified) {
        discarding.set(true);
        return Err(halt);
    }
    let sink = zip.finish().map_err(halt_zip)?.into_inner();
    sink.finish()
}

fn fill(
    zip: &mut ZipWriter<StreamWriter<ChunkSink>>,
    mut entries: mpsc::Receiver<Command>,
    modified: zip::DateTime,
) -> Result<(), Halt> {
    while let Some(command) = entries.blocking_recv() {
        match command {
            Command::Entry(entry) => match entry.into_content() {
                (path, ExportContent::Bytes(bytes)) => {
                    zip.start_file(path, options(modified, Some(bytes.len() as u64)))
                        .map_err(halt_zip)?;
                    zip.write_all(&bytes).map_err(halt_io)?;
                }
                (_, ExportContent::Stored { .. }) => {
                    return Err(Halt::Failed(unexpected(
                        "a stored entry is streamed as a file, never sent whole",
                    )));
                }
            },
            Command::File { path, size_bytes } => {
                zip.start_file(path, options(modified, size_bytes))
                    .map_err(halt_zip)?;
            }
            Command::Chunk(bytes) => zip.write_all(&bytes).map_err(halt_io)?,
            Command::Finish => return Ok(()),
        }
    }
    Err(Halt::Closed)
}

fn halt_io(error: io::Error) -> Halt {
    if error.kind() == io::ErrorKind::BrokenPipe {
        Halt::Closed
    } else {
        Halt::Failed(unexpected(error))
    }
}

fn halt_zip(error: ZipError) -> Halt {
    match error {
        ZipError::Io(error) => halt_io(error),
        other => Halt::Failed(unexpected(other)),
    }
}

fn body(chunks: mpsc::Receiver<Chunk>) -> ByteStream {
    futures_util::stream::unfold(Some(chunks), |state| async move {
        let mut chunks = state?;
        match chunks.recv().await {
            Some(Chunk::Data(bytes)) => Some((Ok(bytes), Some(chunks))),
            Some(Chunk::End) => None,
            None => Some((Err(unexpected("the archive was not finished")), None)),
        }
    })
    .boxed()
}

struct ChunkSink {
    chunks: mpsc::Sender<Chunk>,
    discarding: Rc<Cell<bool>>,
    buffer: Vec<u8>,
    size_bytes: u64,
    hasher: Sha256,
}

impl ChunkSink {
    fn new(chunks: mpsc::Sender<Chunk>, discarding: Rc<Cell<bool>>) -> Self {
        Self {
            chunks,
            discarding,
            buffer: Vec::with_capacity(CHUNK_SIZE),
            size_bytes: 0,
            hasher: Sha256::new(),
        }
    }

    fn send(&mut self, chunk: Chunk) -> io::Result<()> {
        self.chunks
            .blocking_send(chunk)
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn send_buffer(&mut self) -> io::Result<()> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let data = std::mem::replace(&mut self.buffer, Vec::with_capacity(CHUNK_SIZE));
        self.send(Chunk::Data(Bytes::from(data)))
    }

    fn finish(mut self) -> Result<WrittenArchive, Halt> {
        self.send_buffer().map_err(halt_io)?;
        self.send(Chunk::End).map_err(halt_io)?;
        Ok(WrittenArchive {
            size_bytes: self.size_bytes,
            sha256: hex::encode(self.hasher.finalize()),
        })
    }
}

impl Write for ChunkSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.discarding.get() {
            return Ok(bytes.len());
        }
        if self.chunks.is_closed() {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        self.buffer.extend_from_slice(bytes);
        self.hasher.update(bytes);
        self.size_bytes += bytes.len() as u64;
        if self.buffer.len() >= CHUNK_SIZE {
            self.send_buffer()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use chrono::TimeZone;
    use zip::ZipArchive;

    use super::*;

    async fn collect(mut body: ByteStream) -> Result<Vec<u8>, UseCaseError> {
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk?);
        }
        Ok(bytes)
    }

    fn entry(path: &str, bytes: &[u8]) -> Command {
        Command::Entry(ExportEntry::new(path, bytes.to_vec()).unwrap())
    }

    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[3]
            })
            .collect()
    }

    #[tokio::test]
    async fn writes_each_entry_deflated_and_reports_the_size_and_sha256_of_the_archive() {
        let archive = Archive::start(Utc.with_ymd_and_hms(2026, 10, 15, 13, 5, 0).unwrap());
        let csv = "\u{feff}Id;Data da 2ª pesagem;Peso líquido\r\n1;15/10/2026 10:05;18000,5\r\n"
            .repeat(1000);
        let upload = tokio::spawn(collect(archive.body));
        archive
            .entries
            .send(entry("balanca/tickets.csv", csv.as_bytes()))
            .await
            .unwrap();
        archive.entries.send(Command::Finish).await.unwrap();

        let written = archive.writer.await.unwrap().unwrap();
        let bytes = upload.await.unwrap().unwrap();

        assert_eq!(written.size_bytes, bytes.len() as u64);
        assert_eq!(written.sha256, hex::encode(Sha256::digest(&bytes)));
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut file = zip.by_name("balanca/tickets.csv").unwrap();
        assert_eq!(file.compression(), CompressionMethod::Deflated);
        assert!(file.compressed_size() < file.size());
        let modified = file.last_modified().unwrap();
        assert_eq!(
            (
                modified.year(),
                modified.month(),
                modified.day(),
                modified.hour()
            ),
            (2026, 10, 15, 10)
        );
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        assert_eq!(content, csv.as_bytes());
    }

    #[tokio::test]
    async fn streams_a_large_archive_in_several_chunks() {
        let archive = Archive::start(Utc::now());
        let mut body = archive.body;
        let entries = archive.entries;
        let feed = tokio::spawn(async move {
            for index in 0..4 {
                let noise = noise(CHUNK_SIZE, index + 1);
                entries
                    .send(entry(&format!("fiscal/{index}.pdf"), &noise))
                    .await
                    .unwrap();
            }
            entries.send(Command::Finish).await.unwrap();
        });
        let mut chunks = 0;
        let mut total = 0;
        while let Some(chunk) = body.next().await {
            chunks += 1;
            total += chunk.unwrap().len();
        }
        feed.await.unwrap();

        assert!(chunks > 1);
        assert_eq!(
            archive.writer.await.unwrap().unwrap().size_bytes,
            total as u64
        );
    }

    #[tokio::test]
    async fn an_archive_whose_feed_stops_without_finishing_ends_its_body_with_an_error() {
        let archive = Archive::start(Utc::now());
        archive
            .entries
            .send(entry("companhia/membros.csv", b"Id\r\n"))
            .await
            .unwrap();
        drop(archive.entries);

        let uploaded = collect(archive.body).await;

        assert!(uploaded.is_err());
        assert!(matches!(archive.writer.await.unwrap(), Err(Halt::Closed)));
    }

    #[tokio::test]
    async fn a_duplicate_path_fails_the_archive_and_its_body() {
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        archive
            .entries
            .send(entry("estoque/saldos.csv", b"a"))
            .await
            .unwrap();
        archive
            .entries
            .send(entry("estoque/saldos.csv", b"b"))
            .await
            .unwrap();
        let _ = archive.entries.send(Command::Finish).await;

        assert!(matches!(
            archive.writer.await.unwrap(),
            Err(Halt::Failed(_))
        ));
        assert!(upload.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn the_writer_stops_when_the_upload_stops_reading() {
        let archive = Archive::start(Utc::now());
        drop(archive.body);
        let entries = archive.entries;
        let feed = tokio::spawn(async move {
            let noise = noise(4 * CHUNK_SIZE, 7);
            let mut sent = 0;
            for index in 0..16 {
                if entries
                    .send(entry(&format!("fiscal/{index}.pdf"), &noise))
                    .await
                    .is_err()
                {
                    break;
                }
                sent += 1;
            }
            sent
        });

        assert!(matches!(archive.writer.await.unwrap(), Err(Halt::Closed)));
        assert!(feed.await.unwrap() < 16);
    }

    #[tokio::test]
    async fn a_streamed_file_is_written_from_its_chunks() {
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        let video = noise(3 * CHUNK_SIZE + 17, 3);
        for command in [
            Command::File {
                path: "tarefas/fotos-e-videos/1.mp4".to_string(),
                size_bytes: None,
            },
            Command::Chunk(Bytes::copy_from_slice(&video[..CHUNK_SIZE])),
            Command::Chunk(Bytes::copy_from_slice(&video[CHUNK_SIZE..])),
            entry("tarefas/tarefas.csv", b"Id\r\n"),
            Command::Finish,
        ] {
            archive.entries.send(command).await.unwrap();
        }

        archive.writer.await.unwrap().unwrap();
        let mut zip = ZipArchive::new(Cursor::new(upload.await.unwrap().unwrap())).unwrap();
        let mut read = Vec::new();
        zip.by_name("tarefas/fotos-e-videos/1.mp4")
            .unwrap()
            .read_to_end(&mut read)
            .unwrap();
        assert_eq!(read, video);
        assert!(zip.by_name("tarefas/tarefas.csv").is_ok());
    }

    #[tokio::test]
    async fn a_stored_entry_sent_whole_fails_the_archive() {
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        let stored = ExportEntry::stored(
            "tarefas/fotos-e-videos/1.jpg",
            "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/0192f1c2-7a3b-7c4d-8e5f-60718293a4b6",
        )
        .unwrap();
        archive.entries.send(Command::Entry(stored)).await.unwrap();
        let _ = archive.entries.send(Command::Finish).await;

        assert!(matches!(
            archive.writer.await.unwrap(),
            Err(Halt::Failed(_))
        ));
        assert!(upload.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn an_archive_without_entries_is_still_a_valid_empty_zip() {
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        archive.entries.send(Command::Finish).await.unwrap();

        let written = archive.writer.await.unwrap().unwrap();
        let bytes = upload.await.unwrap().unwrap();

        assert_eq!(written.size_bytes, bytes.len() as u64);
        assert_eq!(written.sha256, hex::encode(Sha256::digest(&bytes)));
        assert_eq!(ZipArchive::new(Cursor::new(bytes)).unwrap().len(), 0);
    }

    #[tokio::test]
    async fn keeps_empty_files_and_accented_paths_as_they_are() {
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        archive
            .entries
            .send(entry("companhia/vazio.csv", b""))
            .await
            .unwrap();
        archive
            .entries
            .send(entry(
                "estoque/saída de grãos.csv",
                "Saída;Não\r\n".as_bytes(),
            ))
            .await
            .unwrap();
        archive.entries.send(Command::Finish).await.unwrap();

        archive.writer.await.unwrap().unwrap();
        let bytes = upload.await.unwrap().unwrap();

        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut empty = Vec::new();
        zip.by_name("companhia/vazio.csv")
            .unwrap()
            .read_to_end(&mut empty)
            .unwrap();
        assert!(empty.is_empty());
        let mut accented = String::new();
        zip.by_name("estoque/saída de grãos.csv")
            .unwrap()
            .read_to_string(&mut accented)
            .unwrap();
        assert_eq!(accented, "Saída;Não\r\n");
    }

    #[tokio::test]
    #[ignore = "about 10 s of CPU in a debug build; run with `cargo test -p data_export -- --ignored`"]
    async fn an_archive_with_more_than_65535_entries_stays_readable() {
        const ENTRIES: usize = 65_540;
        let archive = Archive::start(Utc::now());
        let upload = tokio::spawn(collect(archive.body));
        let entries = archive.entries;
        let feed = tokio::spawn(async move {
            for index in 0..ENTRIES {
                entries
                    .send(entry(
                        &format!("fiscal/notas/emitidas/{index}.xml"),
                        b"<n/>",
                    ))
                    .await
                    .unwrap();
            }
            entries.send(Command::Finish).await.unwrap();
        });

        feed.await.unwrap();
        let written = archive.writer.await.unwrap().unwrap();
        let bytes = upload.await.unwrap().unwrap();

        assert_eq!(written.size_bytes, bytes.len() as u64);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.len(), ENTRIES);
        let mut last = Vec::new();
        zip.by_name(&format!("fiscal/notas/emitidas/{}.xml", ENTRIES - 1))
            .unwrap()
            .read_to_end(&mut last)
            .unwrap();
        assert_eq!(last, b"<n/>");
    }
}
