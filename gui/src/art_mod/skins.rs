//! Interface colors and playmats are independent of card images and regions.
//! Only the built-in vector scenes use SVG. Local packs are data-only.
use super::*;
use gpui::{Image, ImageFormat, div, linear_color_stop, linear_gradient};

#[derive(Default)]
pub(super) struct Styles {
    themes: Vec<(String, Skin)>,
    fields: Vec<(String, Scene)>,
    theme: Option<usize>,
    field: Option<usize>,
}

enum Scene {
    Builtin(Arc<Image>),
    Local(Arc<Path>),
}

impl Styles {
    pub(super) fn enabled(&self) -> bool {
        self.theme.is_some() || self.field.is_some()
    }
    pub(super) fn load(root: &Path, personal: &Path) -> Self {
        let (dirs, saved) = discover(root, personal, ArtTab::Interface);
        let themes: Vec<_> = dirs
            .into_iter()
            .filter_map(|(name, dir)| {
                let file = dir.join("theme.json");
                let meta = fs::symlink_metadata(&file).ok()?;
                if !meta.is_file() || meta.len() > 16384 {
                    return None;
                }
                Some((name, Skin::parse(&fs::read_to_string(file).ok()?)?))
            })
            .collect();
        let theme = themes.iter().position(|(n, _)| n == saved.trim());
        let (dirs, saved) = discover(root, personal, ArtTab::Playmat);
        let mut scenes: BTreeMap<String, _> = [
            (
                "Aurora",
                include_bytes!("../../assets/aurora.svg").as_slice(),
            ),
            (
                "Moonrise",
                include_bytes!("../../assets/moonrise.svg").as_slice(),
            ),
        ]
        .into_iter()
        .map(|(n, bytes)| {
            (
                n.into(),
                Scene::Builtin(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    bytes.to_vec(),
                ))),
            )
        })
        .collect();
        for (name, dir) in dirs {
            let file = entries(&dir)
                .filter_map(|f| {
                    if !f.file_type().ok()?.is_file() {
                        return None;
                    }
                    let p = f.path();
                    if !p.file_stem()?.eq_ignore_ascii_case("background") {
                        return None;
                    }
                    Some((priority(&p)?, p))
                })
                .min();
            if let Some((_, path)) = file {
                scenes.insert(name, Scene::Local(path.into()));
            }
        }
        let fields: Vec<_> = scenes.into_iter().collect();
        let field = fields.iter().position(|(n, _)| n == saved.trim());
        Self {
            themes,
            fields,
            theme,
            field,
        }
    }
}

impl ArtMods {
    pub(crate) fn apply_skin(&self) {
        self.styles
            .theme
            .map_or(CLASSIC, |i| self.styles.themes[i].1)
            .apply()
    }

    pub(crate) fn find_theme(&self, query: &str) -> Option<usize> {
        let q = query.trim().to_lowercase();
        self.styles
            .themes
            .iter()
            .position(|(n, _)| n.to_lowercase().contains(&q))
    }

    pub(crate) fn find_playmat(&self, query: &str) -> Option<usize> {
        let q = query.trim().to_lowercase();
        self.styles
            .fields
            .iter()
            .position(|(n, _)| n.to_lowercase().contains(&q))
    }

    pub(crate) fn select_style(
        &mut self,
        root: &Path,
        tab: ArtTab,
        i: Option<usize>,
    ) -> Result<(), String> {
        let styles = &mut self.styles;
        let (active, name) = match tab {
            ArtTab::Interface => (
                &mut styles.theme,
                i.and_then(|i| styles.themes.get(i)).map(|p| &p.0),
            ),
            ArtTab::Playmat => (
                &mut styles.field,
                i.and_then(|i| styles.fields.get(i)).map(|p| &p.0),
            ),
            _ => return Ok(()),
        };
        if i.is_some() && name.is_none() {
            return Err("请刷新后重新选择".into());
        }
        tab.save(root, name.map_or("", String::as_str))?;
        *active = i;
        self.apply_skin();
        Ok(())
    }
    fn background(&self, index: Option<usize>) -> Div {
        let base = || {
            div().size_full().bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x3e203c), 0.),
                linear_color_stop(rgb(0x093c66), 1.),
            ))
        };
        match index.map(|i| &self.styles.fields[i].1) {
            None => base(),
            Some(Scene::Builtin(scene)) => {
                base().child(img(scene.clone()).size_full().object_fit(ObjectFit::Cover))
            }
            Some(Scene::Local(path)) => base().child(
                Photo {
                    path: path.clone(),
                    cache: self.cache.clone(),
                    width: Resolution::Physical(0),
                }
                .or(base(), ObjectFit::Cover, 0.),
            ),
        }
    }
    pub(crate) fn playmat(&self) -> Option<Div> {
        let i = self.styles.field?;
        Some(
            self.background(Some(i))
                .absolute()
                .inset_0()
                .child(div().absolute().inset_0().bg(gpui::rgba(0x040b234d))),
        )
    }
}

fn sample(s: Skin) -> Div {
    col()
        .size_full()
        .bg(rgb(s.bg))
        .p_2()
        .gap(px(6.))
        .child(
            row()
                .h(px(22.))
                .bg(rgb(s.nav))
                .p_1()
                .gap(px(5.))
                .child(div().rounded_full().bg(rgb(s.teal)).size(px(8.)))
                .child(div().rounded_full().bg(rgb(s.ink)).w(px(42.)).h(px(4.)))
                .child(spacer())
                .child(div().rounded_full().bg(rgb(s.gold)).w(px(24.)).h(px(8.))),
        )
        .child(
            row()
                .flex_1()
                .gap(px(6.))
                .children([s.teal, s.purple].map(|accent| {
                    col()
                        .justify_center()
                        .flex_1()
                        .h_full()
                        .rounded(px(5.))
                        .gap(px(5.))
                        .px_2()
                        .bg(rgb(s.panel))
                        .child(div().w(px(18.)).h(px(5.)).rounded_full().bg(rgb(accent)))
                        .child(div().w_full().h(px(3.)).rounded_full().bg(rgb(s.muted)))
                })),
        )
}
impl Desktop {
    pub(super) fn style_list(&self, tab: ArtTab, cx: &mut Cx) -> impl IntoElement {
        let s = &self.art.styles;
        let ui = tab == ArtTab::Interface;
        let count = if ui { s.themes.len() } else { s.fields.len() } + 1;
        let active = if ui { s.theme } else { s.field };
        let mut list = scroll("style-tiles").px_5().gap_2();
        for start in (0..count).step_by(3) {
            let mut line = row().gap_2().flex_shrink_0();
            for idx in start..(start + 3).min(count) {
                let i = idx.checked_sub(1);
                let selected = i == active;
                let (name, tile) = if ui {
                    let (name, colors) = i.map_or(("Midnight", CLASSIC), |i| {
                        (s.themes[i].0.as_str(), s.themes[i].1)
                    });
                    (name, sample(colors))
                } else {
                    (
                        i.map_or("Circuit", |i| s.fields[i].0.as_str()),
                        self.art.background(i),
                    )
                };
                line = line.child(
                    hit(cx, Cmd::Style(tab, i))
                        .w(px(187.))
                        .flex_shrink_0()
                        .rounded(px(10.))
                        .p(px(6.))
                        .bg(rgb(if selected { skin().mint } else { skin().bg }))
                        .border_1()
                        .border_color(rgb(if selected { skin().teal } else { skin().edge }))
                        .hover(|h| h.border_color(rgb(skin().teal)))
                        .child(
                            div()
                                .relative()
                                .h(px(84.))
                                .w_full()
                                .rounded(px(6.))
                                .overflow_hidden()
                                .child(tile),
                        )
                        .child(
                            row()
                                .p_1()
                                .mt_1()
                                .gap_1()
                                .child(bold(name, 13., skin().ink).truncate().flex_1())
                                .child(tag(
                                    if selected { "已启用" } else { "启用" },
                                    if selected { skin().nav } else { skin().slate },
                                    if selected { skin().teal } else { skin().raised },
                                )),
                        ),
                );
            }
            list = list.child(line);
        }
        list
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_is_data_only_and_invalid_colors_cannot_replace_defaults() {
        assert!(Skin::parse(r##"{"panel":"#112233","teal":"#12xx44"}"##).is_none());
        let s = Skin::parse(r##"{"panel":"#112233","teal":"#12bb44"}"##).unwrap();
        assert_eq!((s.panel, s.teal, s.ink), (0x112233, 0x12bb44, CLASSIC.ink));
    }
}
