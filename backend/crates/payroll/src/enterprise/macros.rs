macro_rules! text_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            #[allow(dead_code)]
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

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

#[cfg(test)]
macro_rules! text_enum_tests {
    ($name:ident) => {
        #[test]
        fn every_variant_round_trips_through_its_text() {
            for variant in $name::ALL {
                assert_eq!(variant.as_str().parse::<$name>().unwrap(), *variant);
            }
            assert!("unknown".parse::<$name>().is_err());
        }
    };
}
