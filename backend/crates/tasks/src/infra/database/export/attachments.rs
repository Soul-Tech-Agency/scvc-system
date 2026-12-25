use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use uuid::Uuid;

use crate::infra::database::corrupt;

const CSV: &str = "tarefas/fotos_e_videos.csv";
const FOLDER: &str = "tarefas/fotos-e-videos";
const NO_SECTOR: &str = "sem-setor";
const NO_POINT: &str = "sem-ponto";
const NO_NAME: &str = "sem-nome";
pub const FILES_PER_PAGE: usize = 100;

#[derive(sqlx::FromRow)]
pub struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    observation_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    date: NaiveDate,
    observed_at: DateTime<Utc>,
    point: Option<String>,
    sector_id: Option<Uuid>,
    sector_name: Option<String>,
    area_id: Uuid,
    area_name: String,
}

impl AttachmentRow {
    fn extension(&self) -> &'static str {
        match self.content_type.as_str() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "video/mp4" => "mp4",
            "video/quicktime" => "mov",
            _ => "webm",
        }
    }

    fn key(&self) -> String {
        format!("tasks/{}/{}", self.company_id, self.id)
    }
}

pub async fn rows(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<AttachmentRow>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT a.id, a.company_id, a.observation_id, a.kind, a.content_type, a.size_bytes,
                a.uploaded_by, a.uploaded_at, a.removed_by, a.removed_at,
                o.date, o.created_at AS observed_at, o.point, o.sector_id,
                s.name AS sector_name, area.id AS area_id, area.name AS area_name
         FROM tasks.attachments a
         JOIN tasks.observations o ON o.id = a.observation_id
         LEFT JOIN tasks.sectors s ON s.id = o.sector_id
         LEFT JOIN tasks.tasks t ON o.record_of = 'task' AND t.id = o.record_of_id
         JOIN tasks.areas area ON area.id = COALESCE(s.area_id, t.area_id)
         WHERE a.company_id = $1 AND o.company_id = $1
         ORDER BY o.created_at, o.id, a.uploaded_at, a.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?)
}

fn segment(name: &str) -> String {
    let mut segment = String::new();
    for character in name
        .nfd()
        .filter(|character| !is_combining_mark(*character))
    {
        if character.is_ascii_alphanumeric() {
            segment.push(character);
        } else if !segment.is_empty() && !segment.ends_with('-') {
            segment.push('-');
        }
    }
    let segment = segment.trim_end_matches('-');
    if segment.is_empty() {
        NO_NAME.to_string()
    } else {
        segment.to_string()
    }
}

fn told_apart<K: Ord + Clone>(names: BTreeMap<K, (Uuid, String)>) -> BTreeMap<K, String> {
    let mut groups: BTreeMap<String, Vec<(Uuid, K, String)>> = BTreeMap::new();
    for (key, (order, segment)) in names {
        groups
            .entry(segment.to_lowercase())
            .or_default()
            .push((order, key, segment));
    }
    let mut segments = BTreeMap::new();
    for (_, mut group) in groups {
        group.sort_by_key(|(order, ..)| *order);
        for (index, (_, key, segment)) in group.into_iter().enumerate() {
            let segment = if index == 0 {
                segment
            } else {
                format!("{segment}-{}", index + 1)
            };
            segments.insert(key, segment);
        }
    }
    segments
}

type Folder = Vec<String>;

fn level<K: Ord + Clone>(
    rows: &[&AttachmentRow],
    parents: &[Folder],
    name: impl Fn(&AttachmentRow) -> (K, Uuid, String),
) -> Vec<Folder> {
    let mut names: BTreeMap<Folder, BTreeMap<K, (Uuid, String)>> = BTreeMap::new();
    for (row, parent) in rows.iter().zip(parents) {
        let (key, order, segment) = name(row);
        let entry = names
            .entry(parent.clone())
            .or_default()
            .entry(key)
            .or_insert((order, segment));
        entry.0 = entry.0.min(order);
    }
    let segments: BTreeMap<Folder, BTreeMap<K, String>> = names
        .into_iter()
        .map(|(parent, names)| (parent, told_apart(names)))
        .collect();
    rows.iter()
        .zip(parents)
        .map(|(row, parent)| {
            let (key, ..) = name(row);
            let mut folder = parent.clone();
            folder.push(
                segments
                    .get(parent)
                    .and_then(|segments| segments.get(&key))
                    .cloned()
                    .unwrap_or_else(|| NO_NAME.to_string()),
            );
            folder
        })
        .collect()
}

pub fn paths(rows: &[AttachmentRow]) -> HashMap<Uuid, String> {
    let kept: Vec<&AttachmentRow> = rows.iter().filter(|row| row.removed_at.is_none()).collect();
    let days: Vec<Folder> = kept
        .iter()
        .map(|row| vec![row.date.format("%Y-%m-%d").to_string()])
        .collect();
    let areas = level(&kept, &days, |row| {
        (row.area_id, row.area_id, segment(&row.area_name))
    });
    let sectors = level(&kept, &areas, |row| {
        match (row.sector_id, &row.sector_name) {
            (Some(id), Some(name)) => (Some(id), id, segment(name)),
            _ => (None, Uuid::nil(), NO_SECTOR.to_string()),
        }
    });
    let points = level(&kept, &sectors, |row| match &row.point {
        Some(point) => (Some(point.clone()), row.observation_id, segment(point)),
        None => (None, Uuid::nil(), NO_POINT.to_string()),
    });
    let mut counts: HashMap<Folder, usize> = HashMap::new();
    kept.iter()
        .zip(points)
        .map(|(row, folder)| {
            let count = counts.entry(folder.clone()).or_default();
            *count += 1;
            let time = row.observed_at.with_timezone(&Sao_Paulo).format("%H%M");
            let path = format!(
                "{FOLDER}/{}/{time}-{count}.{}",
                folder.join("/"),
                row.extension()
            );
            (row.id, path)
        })
        .collect()
}

pub fn csv(
    rows: &[AttachmentRow],
    paths: &HashMap<Uuid, String>,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da observação",
        "Tipo",
        "Formato",
        "Tamanho em bytes",
        "Enviado por",
        "Enviado em",
        "Removido por",
        "Removido em",
        "Caminho no arquivo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.observation_id),
            CsvField::text(if row.kind == "photo" {
                "Foto"
            } else {
                "Vídeo"
            }),
            CsvField::text(row.extension().to_uppercase()),
            CsvField::integer(row.size_bytes),
            CsvField::uuid(row.uploaded_by),
            CsvField::date_time(row.uploaded_at),
            row.removed_by.map(CsvField::uuid).unwrap_or_default(),
            row.removed_at.map(CsvField::date_time).unwrap_or_default(),
            paths
                .get(&row.id)
                .map(|path| CsvField::text(path.as_str()))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(CSV).map_err(corrupt)
}

/// Each file kept, with its path in the .zip and its key.
pub fn stored(rows: &[AttachmentRow]) -> Vec<(String, String)> {
    let mut paths = paths(rows);
    rows.iter()
        .filter_map(|row| paths.remove(&row.id).map(|path| (path, row.key())))
        .collect()
}

pub fn files_page(
    mut files: Vec<(String, String)>,
    page: usize,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    files.sort();
    let start = page.saturating_mul(FILES_PER_PAGE);
    let entries = files
        .iter()
        .skip(start)
        .take(FILES_PER_PAGE)
        .map(|(path, key)| ExportEntry::stored(path.as_str(), key.as_str()).map_err(corrupt))
        .collect::<Result<_, _>>()?;
    Ok((entries, files.len() > start.saturating_add(FILES_PER_PAGE)))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn row(
        area: (Uuid, &str),
        sector: Option<(Uuid, &str)>,
        point: Option<&str>,
        at: DateTime<Utc>,
    ) -> AttachmentRow {
        AttachmentRow {
            id: Uuid::now_v7(),
            company_id: Uuid::nil(),
            observation_id: Uuid::now_v7(),
            kind: "photo".to_string(),
            content_type: "image/jpeg".to_string(),
            size_bytes: 1,
            uploaded_by: Uuid::nil(),
            uploaded_at: at,
            removed_by: None,
            removed_at: None,
            date: at.with_timezone(&Sao_Paulo).date_naive(),
            observed_at: at,
            point: point.map(str::to_string),
            sector_id: sector.map(|(id, _)| id),
            sector_name: sector.map(|(_, name)| name.to_string()),
            area_id: area.0,
            area_name: area.1.to_string(),
        }
    }

    #[test]
    fn a_name_loses_its_accents_and_runs_of_other_characters_become_one_hyphen() {
        assert_eq!(segment("Silos e Armazenagem"), "Silos-e-Armazenagem");
        assert_eq!(segment("Barracão"), "Barracao");
        assert_eq!(segment("Caixa d'água  (norte)"), "Caixa-d-agua-norte");
        assert_eq!(segment("!!!"), "sem-nome");
    }

    #[test]
    fn a_photo_goes_in_the_folders_of_its_day_area_sector_and_point() {
        let at = Utc.with_ymd_and_hms(2026, 10, 17, 11, 32, 0).unwrap();
        let area = (Uuid::now_v7(), "Barracão");
        let photo = row(area, Some((Uuid::now_v7(), "Oficina")), Some("telhado"), at);
        let second = row(
            area,
            Some((photo.sector_id.unwrap(), "Oficina")),
            Some("telhado"),
            at,
        );
        let loose = row(area, None, None, at);

        let paths = paths(&[photo, second, loose]);

        let mut found: Vec<&String> = paths.values().collect();
        found.sort();
        assert_eq!(
            found,
            [
                "tarefas/fotos-e-videos/2026-10-17/Barracao/Oficina/telhado/0832-1.jpg",
                "tarefas/fotos-e-videos/2026-10-17/Barracao/Oficina/telhado/0832-2.jpg",
                "tarefas/fotos-e-videos/2026-10-17/Barracao/sem-setor/sem-ponto/0832-1.jpg",
            ]
        );
    }

    #[test]
    fn names_that_give_the_same_segment_are_told_apart_in_the_order_of_their_ids() {
        let at = Utc.with_ymd_and_hms(2026, 10, 17, 11, 32, 0).unwrap();
        let first = (Uuid::now_v7(), "Barracão");
        let second = (Uuid::now_v7(), "barracao");
        let older = row(first, None, None, at);
        let newer = row(second, None, None, at);
        let (older_id, newer_id) = (older.id, newer.id);

        let paths = paths(&[newer, older]);

        assert!(paths[&older_id].contains("/Barracao/"));
        assert!(paths[&newer_id].contains("/barracao-2/"));
    }

    #[test]
    fn removed_files_have_no_path_and_pages_hold_a_hundred_files_by_path() {
        let at = Utc.with_ymd_and_hms(2026, 10, 17, 11, 32, 0).unwrap();
        let area = (Uuid::now_v7(), "Geral");
        let mut rows: Vec<AttachmentRow> = (0..150).map(|_| row(area, None, None, at)).collect();
        rows[0].removed_at = Some(at);
        rows[0].removed_by = Some(Uuid::nil());

        let (first, more) = files_page(stored(&rows), 0).unwrap();
        let (second, last) = files_page(stored(&rows), 1).unwrap();

        assert!(!paths(&rows).contains_key(&rows[0].id));
        assert_eq!((first.len(), more), (100, true));
        assert_eq!((second.len(), last), (49, false));
        let mut all: Vec<&str> = first.iter().chain(&second).map(ExportEntry::path).collect();
        let sorted = {
            let mut sorted = all.clone();
            sorted.sort();
            sorted
        };
        assert_eq!(all, sorted);
        all.dedup();
        assert_eq!(all.len(), 149);
    }
}
