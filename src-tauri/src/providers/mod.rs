pub mod secrets;
pub mod subsonic;

use crate::models::ProviderInfo;

/// Unified extension boundary for music catalog & audio sources.
pub trait MediaProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn supports_lossless(&self) -> bool;
    fn capabilities(&self) -> &'static [&'static str];
    fn status(&self) -> &'static str {
        "active"
    }
    fn description(&self) -> &'static str;
}

pub struct LocalLibraryProvider;

impl MediaProvider for LocalLibraryProvider {
    fn id(&self) -> &'static str {
        "local"
    }

    fn display_name(&self) -> &'static str {
        crate::i18n::tr("Локальная библиотека", "Local Library")
    }

    fn supports_lossless(&self) -> bool {
        true
    }

    fn capabilities(&self) -> &'static [&'static str] {
        &["scan", "tags", "lyrics", "bit-perfect", "offline"]
    }

    fn description(&self) -> &'static str {
        crate::i18n::tr(
            "Прямое декодирование FLAC, ALAC, WAV, AIFF, MP3, Opus, Ogg, AAC с локальных папок.",
            "Direct decoding of FLAC, ALAC, WAV, AIFF, MP3, Opus, Ogg, and AAC from local folders.",
        )
    }
}

pub struct ProviderRegistry {
    providers: Vec<Box<dyn MediaProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            providers: Vec::new(),
        };
        reg.register(Box::new(LocalLibraryProvider));
        reg
    }

    pub fn register(&mut self, provider: Box<dyn MediaProvider>) {
        self.providers.push(provider);
    }

    pub fn list(&self) -> Vec<ProviderInfo> {
        self.providers
            .iter()
            .map(|p| ProviderInfo {
                id: p.id().to_string(),
                display_name: p.display_name().to_string(),
                status: p.status().to_string(),
                supports_lossless: p.supports_lossless(),
                description: p.description().to_string(),
            })
            .collect()
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}
