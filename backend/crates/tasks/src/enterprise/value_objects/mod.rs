macro_rules! text_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            #[cfg(test)]
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(&self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = shared_kernel::DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok($name::$variant),)+
                    _ => Err(shared_kernel::DomainError::Invalid {
                        field: $field,
                        message: $message.to_string(),
                    }),
                }
            }
        }
    };
}

pub mod attachment_kind;
pub mod brasilia;
pub mod figures;
pub mod month;
pub mod observation_situation;
pub mod people;
pub mod person_ref;
pub mod priority;
pub mod record_of;
pub mod recurrence;
pub mod run_situation;
pub mod score;
pub mod task_file_kind;
pub mod task_origin;
pub mod task_situation;
pub mod task_status;
pub mod text;
pub mod timeline_kind;
