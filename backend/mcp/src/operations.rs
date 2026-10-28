use std::collections::BTreeMap;

pub const FILE: &str = include_str!("fixtures/assistant-operations.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Read,
    FullRead,
    WritePt,
    Write,
    WriteS,
    Purge,
    Closed,
    Internal,
}

impl Class {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "read" => Self::Read,
            "full_read" => Self::FullRead,
            "write_pt" => Self::WritePt,
            "write" => Self::Write,
            "write_s" => Self::WriteS,
            "purge" => Self::Purge,
            "closed" => Self::Closed,
            "internal" => Self::Internal,
            _ => return None,
        })
    }

    pub fn is_read(self) -> bool {
        matches!(self, Self::Read | Self::FullRead)
    }

    pub fn is_write(self) -> bool {
        matches!(self, Self::WritePt | Self::Write | Self::WriteS)
    }

    pub fn reached_by(self, scope: &str) -> bool {
        scope.split(' ').any(|scope| match scope {
            "full" => self.is_read() || self.is_write(),
            "partners_titles" => matches!(self, Self::Read | Self::WritePt),
            "read" => self == Self::Read,
            _ => false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delete {
    No,
    Soft,
    Physical,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub class: Class,
    pub delete: Delete,
    pub label: String,
}

#[derive(Debug, Default)]
pub struct Operations(BTreeMap<String, Entry>);

fn word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim_start()),
        None => (text, ""),
    }
}

impl Operations {
    pub fn embedded() -> Result<Self, String> {
        Self::parse(FILE)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut entries = BTreeMap::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |what: &str| format!("assistant-operations line {}: {what}", number + 1);
            let (id, rest) = word(line);
            let (class, rest) = word(rest);
            let (delete, label) = word(rest);
            let class = Class::parse(class).ok_or_else(|| at("unknown class"))?;
            let delete = match delete {
                "-" => Delete::No,
                "soft" => Delete::Soft,
                "physical" => Delete::Physical,
                _ => return Err(at("unknown delete kind")),
            };
            let entry = Entry {
                class,
                delete,
                label: label.to_owned(),
            };
            if entries.insert(id.to_owned(), entry).is_some() {
                return Err(at("duplicated operation"));
            }
        }
        Ok(Self(entries))
    }

    pub fn get(&self, operation_id: &str) -> Option<&Entry> {
        self.0.get(operation_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Entry)> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_copy_equals_the_api_classification() {
        assert!(
            FILE == include_str!("../../assistant-operations.txt"),
            "mcp/src/fixtures/assistant-operations.txt differs from backend/assistant-operations.txt: \
             resync the copy with `cp backend/assistant-operations.txt backend/mcp/src/fixtures/assistant-operations.txt`"
        );
    }

    #[test]
    fn parses_the_adr_format() {
        let operations = Operations::parse(
            "# comment\n\nfarming_field_list   read  -  Listar talhões\n\
             farming_field_remove  write  soft  Remover talhão\n\
             farming_field_purge purge physical -\n",
        )
        .unwrap();
        let list = operations.get("farming_field_list").unwrap();
        assert_eq!(list.class, Class::Read);
        assert_eq!(list.label, "Listar talhões");
        let remove = operations.get("farming_field_remove").unwrap();
        assert_eq!((remove.class, remove.delete), (Class::Write, Delete::Soft));
        assert_eq!(operations.get("farming_field_purge").unwrap().label, "-");
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(Operations::parse("a read - x\na read - x").is_err());
        assert!(Operations::parse("a unknown - x").is_err());
        assert!(Operations::parse("a read maybe x").is_err());
    }

    #[test]
    fn scopes_reach_their_classes() {
        assert!(Class::Read.reached_by("read"));
        assert!(!Class::FullRead.reached_by("read"));
        assert!(!Class::WritePt.reached_by("read"));
        assert!(Class::WritePt.reached_by("partners_titles"));
        assert!(!Class::Write.reached_by("partners_titles"));
        for class in [Class::FullRead, Class::Write, Class::WriteS, Class::WritePt] {
            assert!(class.reached_by("full"), "{class:?}");
        }
        for class in [Class::Purge, Class::Closed, Class::Internal] {
            assert!(!class.reached_by("full"), "{class:?}");
        }
    }

    #[test]
    fn the_embedded_file_parses() {
        assert!(Operations::embedded().unwrap().iter().count() > 100);
    }
}
