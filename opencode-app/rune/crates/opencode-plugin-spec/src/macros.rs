
pub trait Record {
    const NAME: &'static str;
    const FIELDS: &'static [&'static str];
    const CALLBACKS: &'static [&'static str];
    const HANDLES: &'static [&'static str];

    fn knows(key: &str) -> bool {
        Self::FIELDS.contains(&key) || Self::CALLBACKS.contains(&key) || Self::HANDLES.contains(&key)
    }
}

#[macro_export]
#[doc(hidden)]
macro_rules! impl_record {
    ($name:ident, [$($field:literal),*], [$($callback:literal),*], [$($handle:literal),*]) => {
        impl $crate::Record for $name {
            const NAME: &'static str = stringify!($name);
            const FIELDS: &'static [&'static str] = &[$($field),*];
            const CALLBACKS: &'static [&'static str] = &[$($callback),*];
            const HANDLES: &'static [&'static str] = &[$($handle),*];
        }
    };
}

#[macro_export]
#[doc(hidden)]
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $(#[$first_meta:meta])*
            $first:ident = $first_value:literal,
            $(
                $(#[$variant_meta:meta])*
                $variant:ident = $value:literal,
            )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $(#[$first_meta])*
            #[default]
            $first,
            $(
                $(#[$variant_meta])*
                $variant,
            )*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$name::$first, $($name::$variant),*];

            pub fn as_str(self) -> &'static str {
                match self {
                    $name::$first => $first_value,
                    $($name::$variant => $value,)*
                }
            }

            #[allow(clippy::should_implement_trait)]
            pub fn parse(s: &str) -> Option<Self> {
                match s {
                    $first_value => Some($name::$first),
                    $($value => Some($name::$variant),)*
                    _ => None,
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = <::std::borrow::Cow<'de, str> as ::serde::Deserialize>::deserialize(deserializer)?;
                $name::parse(&s).ok_or_else(|| {
                    let expected: Vec<&str> = $name::ALL.iter().map(|v| v.as_str()).collect();
                    ::serde::de::Error::custom(format_args!("unknown {} `{}`, expected one of: {}", stringify!($name), s, expected.join(", ")))
                })
            }
        }
    };
}