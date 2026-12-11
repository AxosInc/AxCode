
use std::path::Path;
use std::sync::Arc;

use betteroffice_fonts::{BundledFontOptions, BundledFonts, FontFaceHandle, FontLoading, FontManager, FontPack, FontProvider, FontSource, LastResortOffice};

#[derive(Clone)]
pub struct FontPacks {
    provider: Arc<Packs>,
}

struct Packs {
    compiled: BundledFonts,
    cjk: Option<BundledFonts>,
}

impl FontPacks {
    pub fn new(cjk: Option<&Path>) -> FontPacks {
        let compiled = BundledFonts::new(BundledFontOptions { packs: vec![FontPack::Latin, FontPack::Intl], base_url: None }).unwrap_or_default();
        let cjk = cjk
            .and_then(|dir| BundledFonts::from_pack_directories(vec![(FontPack::Cjk, dir.to_path_buf())]).ok())
            .filter(|b| b.pack_diagnostics().is_empty() && b.bundled_packs().is_some_and(|p| p.contains(&FontPack::Cjk)));
        FontPacks { provider: Arc::new(Packs { compiled, cjk }) }
    }

    pub fn has_cjk(&self) -> bool {
        self.provider.cjk.is_some()
    }

    pub fn source(&self) -> FontSource {
        FontSource::Provider(self.provider.clone())
    }

    pub fn resolve(&self, family: &str, bold: bool, italic: bool, scripts: &[String], office: LastResortOffice) -> Vec<FontFaceHandle> {
        FontManager::new(&self.source(), FontLoading::OnDemand).map(|m| m.resolve(family, bold, italic, scripts, office)).unwrap_or_default()
    }

    pub fn script_face(&self, script: &str, bold: bool) -> Option<FontFaceHandle> {
        self.provider.resolve_script_fallback(script, bold, false)
    }

    pub fn face(&self, family: &str, bold: bool, italic: bool, office: LastResortOffice) -> Option<(FontFaceHandle, Vec<u8>)> {
        self.resolve(family, bold, italic, &[], office).into_iter().find_map(|h| h.load().ok().map(|bytes| (h, bytes)))
    }
}

impl FontProvider for Packs {
    fn resolve_family(&self, family: &str, bold: bool, italic: bool) -> Option<FontFaceHandle> {
        self.compiled.resolve_family(family, bold, italic).or_else(|| self.cjk.as_ref()?.resolve_family(family, bold, italic))
    }

    fn resolve_script_fallback(&self, script: &str, bold: bool, italic: bool) -> Option<FontFaceHandle> {
        match &self.cjk {
            Some(cjk) if script.starts_with("cjk") => cjk.resolve_script_fallback(script, bold, italic),
            _ => self.compiled.resolve_script_fallback(script, bold, italic),
        }
    }

    fn resolve_family_script_fallback(&self, family: &str, script: &str, bold: bool, italic: bool) -> Option<FontFaceHandle> {
        match &self.cjk {
            Some(cjk) if script.starts_with("cjk") => cjk.resolve_family_script_fallback(family, script, bold, italic),
            _ => self.compiled.resolve_family_script_fallback(family, script, bold, italic),
        }
    }

    fn resolve_glyph_fallback(&self, family: &str, bold: bool, italic: bool, office: LastResortOffice) -> Option<FontFaceHandle> {
        self.compiled.resolve_glyph_fallback(family, bold, italic, office)
    }

    fn resolve_last_resort(&self, family: &str, bold: bool, italic: bool, office: LastResortOffice) -> FontFaceHandle {
        self.compiled.resolve_last_resort(family, bold, italic, office)
    }

    fn bundled_packs(&self) -> Option<Vec<FontPack>> {
        let mut packs = vec![FontPack::Latin, FontPack::Intl];
        if self.cjk.is_some() {
            packs.push(FontPack::Cjk);
        }
        Some(packs)
    }
}

pub fn cjk_text(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F))
}