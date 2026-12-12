//! egui fonts from the drive's shared `system/fonts/` (ABI v2, D9).
//!
//! `fonts.conf` maps families to files, one per line:
//! `proportional = Ubuntu-Light.ttf, egui-icons.ttf`. Without it every font in
//! the folder is used for both families, in name order. Apps carry no fonts of
//! their own unless built with the `embedded-fonts` feature.

use crate::sys;
use egui::epaint::text::{FontData, FontDefinitions, FontTweak};
use egui::FontFamily;
use std::collections::BTreeMap;
use std::sync::Arc;

const DIR: &str = "fonts/";

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file)
}

/// Parses `family = a.ttf, b.ttf` lines; `#` starts a comment.
pub fn parse_conf(conf: &str) -> BTreeMap<String, Vec<String>> {
    conf.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            let files = v.split(',').map(str::trim).filter(|f| !f.is_empty()).map(str::to_string).collect();
            (k.trim().to_lowercase(), files)
        })
        .collect()
}

/// Builds font definitions from the system files: the `proportional` and
/// `monospace` families. Only the files those families name are read.
pub fn from_system() -> Result<FontDefinitions, String> {
    build(false)
}

/// Fonts whose families an app has to ask for ([`with_document_fonts`]).
fn is_document_font(file: &str) -> bool {
    file.starts_with("Liberation")
}

fn build(documents: bool) -> Result<FontDefinitions, String> {
    let files: Vec<String> = sys::system_list()
        .lines()
        .filter(|p| p.starts_with(DIR))
        .filter(|p| {
            let p = p.to_ascii_lowercase();
            p.ends_with(".ttf") || p.ends_with(".otf")
        })
        .map(|p| p[DIR.len()..].to_string())
        .collect();
    if files.is_empty() {
        return Err("a system/fonts mappa hiányzik vagy üres".into());
    }
    let conf = sys::system_read(&format!("{DIR}fonts.conf")).map(|b| parse_conf(&String::from_utf8_lossy(&b)));

    // The families to build and the files each one wants, in order.
    let mut families: Vec<(FontFamily, Vec<String>)> = Vec::new();
    for (family, key) in [(FontFamily::Proportional, "proportional"), (FontFamily::Monospace, "monospace")] {
        let wanted = match conf.as_ref().and_then(|c| c.get(key)) {
            Some(list) => list.iter().map(|f| stem(f).to_string()).collect(),
            None => files.iter().filter(|f| !is_document_font(f)).map(|f| stem(f).to_string()).collect(),
        };
        families.push((family, wanted));
    }
    if documents {
        for (key, list) in conf.iter().flatten().filter(|(k, _)| k.starts_with("doc-")) {
            families.push((FontFamily::Name(key.as_str().into()), list.iter().map(|f| stem(f).to_string()).collect()));
        }
    }

    // Read only the files some family uses.
    let mut defs = FontDefinitions::empty();
    for f in &files {
        let name = stem(f);
        if !families.iter().any(|(_, w)| w.iter().any(|n| n == name)) {
            continue;
        }
        let Some(bytes) = sys::system_read(&format!("{DIR}{f}")) else { continue };
        let mut data = FontData::from_owned(bytes);
        if name == "egui-icons" {
            data = data.tweak(FontTweak { scale: 0.90, ..Default::default() }); // as egui's own setup
        }
        defs.font_data.insert(name.to_string(), Arc::new(data));
    }

    for (family, wanted) in families {
        let is_base = matches!(family, FontFamily::Proportional | FontFamily::Monospace);
        let chosen: Vec<String> = wanted
            .into_iter()
            .filter(|n| {
                let ok = defs.font_data.contains_key(n);
                if !ok {
                    sys::log(&format!("fonts.conf: hiányzó font: {n}"));
                }
                ok
            })
            .collect();
        if chosen.is_empty() {
            if is_base {
                return Err(format!("nincs használható font a(z) {family:?} családhoz"));
            }
            continue;
        }
        defs.families.insert(family, chosen);
    }
    Ok(defs)
}

/// The font definitions an app sees: the base families, and with `documents`
/// the document families too (for apps that write the same fonts into files,
/// such as a PDF export).
pub fn definitions(documents: bool) -> Result<FontDefinitions, String> {
    build(documents)
}

/// Adds the document font families of `fonts.conf` (`doc-sans`, `doc-serif-bold`…)
/// to a context, for apps that show documents. Returns whether `doc-sans` is there.
pub fn with_document_fonts(ctx: &egui::Context) -> bool {
    match build(true) {
        Ok(defs) => {
            let ok = defs.families.contains_key(&FontFamily::Name("doc-sans".into()));
            if ok {
                ctx.set_fonts(defs);
            }
            ok
        }
        Err(_) => false,
    }
}

/// An egui context with the drive's fonts and the FluxOS theme. Use this instead of
/// `egui::Context::default()`.
pub fn new_context() -> egui::Context {
    let ctx = egui::Context::default();
    match from_system() {
        Ok(defs) => ctx.set_fonts(defs),
        Err(e) if cfg!(feature = "embedded-fonts") => {
            sys::log(&format!("FluxOS: {e}; a beépített fontok maradnak"));
        }
        Err(e) => panic!("FluxOS: {e}. Futtasd a build.sh-t, hogy a fontok a meghajtóra kerüljenek."),
    }
    crate::theme::apply(&ctx);
    crate::apply_settings(&ctx);
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conf_parsing() {
        let c = parse_conf("# komment\nproportional = A.ttf, b.otf # vége\n monospace=Hack.ttf\nzaj\n");
        assert_eq!(c["proportional"], vec!["A.ttf", "b.otf"]);
        assert_eq!(c["monospace"], vec!["Hack.ttf"]);
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn repo_system_fonts_load() {
        // The native stub reads the repo's assets/system.
        let d = from_system().expect("assets/system/fonts");
        assert_eq!(d.families[&FontFamily::Proportional][0], "Ubuntu-Light");
        assert_eq!(d.families[&FontFamily::Monospace][0], "Hack-Regular");
        assert!(!d.font_data.keys().any(|k| k.starts_with("Liberation")), "document fonts are only read on request");
        let d = build(true).unwrap();
        assert_eq!(d.families[&FontFamily::Name("doc-serif-bold".into())][0], "LiberationSerif-Bold");
        assert_eq!(d.families.len(), 8);
    }
}
