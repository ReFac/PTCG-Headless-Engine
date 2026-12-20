//! Local, data-only artwork packs. Only exact printings in the current library
//! can be displayed. The engine, saved decks and generated SVGs stay independent.
use super::*;
use cardlab::library::user_root;
use gpui::{Div, ImageCacheItem, ObjectFit, RenderImage, RenderOnce, Resource, StyledImage, img};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    rc::Rc,
    sync::Arc,
};

mod skins;
use skins::Styles;

const DIR: &str = "mods/card-art";
const BACKS: &str = "mods/card-backs";
const ACTIVE: &str = "active.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArtTab {
    Faces,
    Backs,
    Interface,
    Playmat,
}

impl ArtTab {
    fn dir(self) -> &'static str {
        match self {
            Self::Faces => DIR,
            Self::Backs => BACKS,
            Self::Interface => "mods/ui-themes",
            Self::Playmat => "mods/playmats",
        }
    }

    fn save(self, root: &Path, name: &str) -> Result<(), String> {
        let dir = user_root(root).join(self.dir());
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join(ACTIVE), format!("{name}\n")))
            .map_err(|e| ui_format!("无法保存卡图设置：{e}", "Could not save Mod settings · {e}"))
    }
}

struct Pack {
    name: String,
    images: HashMap<usize, Arc<Path>>,
}

struct Back {
    name: String,
    path: Arc<Path>,
}

fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

fn folders(dir: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    entries(dir).filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        (entry.file_type().ok()?.is_dir()
            && !name.starts_with('.')
            && name.trim() == name
            && !name.contains(['\n', '\r']))
        .then(|| (name, entry.path()))
    })
}

fn discover(bundled: &Path, personal: &Path, tab: ArtTab) -> (BTreeMap<String, PathBuf>, String) {
    let bundled = bundled.join(tab.dir());
    let personal = personal.join(tab.dir());
    let mut dirs = folders(&bundled).collect::<BTreeMap<_, _>>();
    if personal != bundled {
        dirs.extend(folders(&personal));
    }
    // A blank personal selection explicitly disables the packaged default.
    let saved = fs::read_to_string(personal.join(ACTIVE))
        .or_else(|_| fs::read_to_string(bundled.join(ACTIVE)))
        .or_else(|_| fs::read_to_string(bundled.join("default.txt")))
        .unwrap_or_default();
    (dirs, saved)
}

fn priority(path: &Path) -> Option<usize> {
    let ext = path.extension()?.to_str()?;
    ["png", "webp", "jpg", "jpeg"]
        .iter()
        .position(|s| ext.eq_ignore_ascii_case(s))
}

impl Pack {
    fn scan(name: String, dir: &Path, index: &HashMap<(&str, &str), usize>) -> Self {
        let mut images: HashMap<usize, Arc<Path>> = HashMap::new();
        // Do not follow directory links, or derive a path from the selection file.
        if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
            return Self { name, images };
        }
        for (set, folder) in folders(dir) {
            for entry in entries(&folder) {
                let path = entry.path();
                let Some(rank) = priority(&path) else {
                    continue;
                };
                let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let Some(&i) = index.get(&(set.as_str(), id)) else {
                    continue;
                };
                if !entry.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                if let Some(old) = images.get(&i)
                    && (priority(old), old.as_ref()) <= (Some(rank), path.as_path())
                {
                    continue;
                }
                images.insert(i, path.into());
            }
        }
        Self { name, images }
    }
}

#[derive(Default)]
pub(super) struct ArtMods {
    pub(super) texture: u32,
    styles: Styles,
    packs: Vec<Pack>,
    active: Option<usize>,
    backs: Vec<Back>,
    active_back: [Option<usize>; 2],
    cache: Rc<RefCell<Cache>>,
}

impl ArtMods {
    pub(super) fn open(root: &Path, lib: &Library) -> Self {
        Self::from_dirs(root, &user_root(root), lib)
    }

    fn from_dirs(bundled: &Path, personal: &Path, lib: &Library) -> Self {
        let (dirs, saved) = discover(bundled, personal, ArtTab::Faces);
        let index = (0..lib.c.cards.len())
            .filter_map(|i| {
                let p = lib.c.printing(i)?;
                Some(((p.set_code.as_str(), p.official_id.as_str()), i))
            })
            .collect();
        let packs: Vec<_> = dirs
            .into_iter()
            .map(|(name, path)| Pack::scan(name, &path.join(lib.region), &index))
            .collect();
        let active = packs.iter().position(|pack| pack.name == saved.trim());
        let (dirs, saved) = discover(bundled, personal, ArtTab::Backs);
        let backs: Vec<_> = dirs
            .into_iter()
            .filter_map(|(name, dir)| {
                let (_, path) = entries(&dir)
                    .filter(|file| file.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|file| {
                        let path = file.path();
                        if !path.file_stem()?.eq_ignore_ascii_case("back") {
                            return None;
                        }
                        Some((priority(&path)?, path))
                    })
                    .min()?;
                Some(Back {
                    name,
                    path: path.into(),
                })
            })
            .collect();
        let sleeve_dir = personal.join(BACKS);
        // Treat an old single choice (including an explicit blank) as applying
        // to both seats. New installations start with contrasting sleeves.
        let saved = saved.trim().to_owned();
        let choices = fs::read(sleeve_dir.join("seats.json"))
            .ok()
            .and_then(|v| serde_json::from_slice::<[String; 2]>(&v).ok())
            .unwrap_or_else(|| {
                let second = if !sleeve_dir.join(ACTIVE).exists()
                    && backs.iter().any(|b| b.name == "Polar Tide")
                {
                    "Polar Tide".to_owned()
                } else {
                    saved.clone()
                };
                [saved, second]
            });
        let active_back = choices.map(|name| backs.iter().position(|back| back.name == name));
        Self {
            styles: Styles::load(bundled, personal),
            packs,
            active,
            backs,
            active_back,
            ..Self::default()
        }
    }

    pub(super) fn open_folder(root: &Path, tab: ArtTab, cx: &App) -> Result<(), String> {
        let dir = user_root(root).join(tab.dir());
        fs::create_dir_all(&dir)
            .map_err(|e| ui_format!("无法创建卡图目录：{e}", "Could not create folder · {e}"))?;
        cx.open_with_system(&dir);
        Ok(())
    }

    pub(super) fn enabled(&self) -> bool {
        self.active.is_some()
            || self.active_back.iter().any(Option::is_some)
            || self.styles.enabled()
    }

    pub(super) fn choose(&mut self, root: &Path, choice: Option<usize>) -> Result<(), String> {
        let name = match choice {
            Some(i) => &self.packs.get(i).ok_or("卡图包已变更，请刷新")?.name,
            None => "",
        };
        ArtTab::Faces.save(root, name)?;
        self.active = choice;
        Ok(())
    }

    pub(super) fn find_pack(&self, query: &str) -> Option<usize> {
        let q = query.trim().to_lowercase();
        self.packs
            .iter()
            .position(|p| p.name.to_lowercase().contains(&q))
    }

    fn back_name(&self, seat: usize) -> &str {
        self.active_back[seat].map_or(tr("原版卡背"), |n| &self.backs[n].name)
    }
    pub(super) fn choose_back(
        &mut self,
        root: &Path,
        seat: usize,
        choice: Option<usize>,
    ) -> Result<(), String> {
        let name = match choice {
            Some(i) => &self.backs.get(i).ok_or("卡背包已变更，请刷新")?.name,
            None => "",
        };
        let mut names = self
            .active_back
            .map(|n| n.map_or("", |i| self.backs[i].name.as_str()));
        *names.get_mut(seat).ok_or("Invalid seat")? = name;
        let dir = user_root(root).join(BACKS);
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join("seats.json"), serde_json::to_vec(&names)?))
            .map_err(|e| e.to_string())?;
        self.active_back[seat] = choice;
        Ok(())
    }

    fn back_photo(&self, choice: Option<usize>, width: f32) -> Option<Photo> {
        let back = self.backs.get(choice?)?;
        Some(Photo {
            path: back.path.clone(),
            cache: self.cache.clone(),
            width: Resolution::Logical(width),
        })
    }

    pub(super) fn file(&self, id: usize) -> Option<PathBuf> {
        Some(self.packs.get(self.active?)?.images.get(&id)?.to_path_buf())
    }
    pub(super) fn gallery(&self, path: PathBuf) -> Photo {
        Photo {
            path: path.into(),
            cache: self.cache.clone(),
            width: Resolution::Physical(self.texture),
        }
    }
    pub(super) fn photo(&self, id: usize) -> Option<Photo> {
        let path = self.packs.get(self.active?)?.images.get(&id)?;
        Some(Photo {
            path: path.clone(),
            cache: self.cache.clone(),
            width: Resolution::Physical(self.texture),
        })
    }

    // Drop textures after they leave the current view. Keeping every page of
    // full-resolution pictures resident would consume many GB in the editor.
    pub(super) fn sweep(&self, clear: bool, win: &mut Window, cx: &mut App) {
        self.cache.borrow_mut().retain(|_, entry| {
            if !clear && std::mem::take(&mut entry.used) {
                return true;
            }
            for (_, small) in entry.sizes.drain() {
                cx.drop_image(small, Some(win));
            }
            if let Some(Ok(image)) = entry.item.get() {
                cx.drop_image(image, Some(win))
            }
            false
        });
    }
}

type Cache = HashMap<Arc<Path>, Texture>;

struct Texture {
    used: bool,
    item: ImageCacheItem,
    sizes: HashMap<u32, Arc<RenderImage>>,
}

// Downsample a shared sleeve once per size class. A single GPU sample per
// pixel otherwise aliases delicate linework on the tiny face-down prizes.
// The BGRA channels stay in the original order throughout the box filter.
fn sleeve_texture(source: &RenderImage, width: u32) -> Option<Arc<RenderImage>> {
    let size = source.size(0);
    let (w, h) = (u32::from(size.width), u32::from(size.height));
    if w <= width || h == 0 {
        return None;
    }
    let pixels = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, source.as_bytes(0)?)?;
    let small = image::imageops::thumbnail(&pixels, width, (h * width / w).max(1));
    Some(Arc::new(RenderImage::new([image::Frame::new(small)])))
}

#[derive(Clone, Copy)]
enum Resolution {
    Logical(f32),
    Physical(u32),
}
#[derive(Clone)]
pub(super) struct Photo {
    width: Resolution,
    path: Arc<Path>,
    cache: Rc<RefCell<Cache>>,
}

#[derive(IntoElement)]
struct Picture {
    photo: Photo,
    fallback: Div,
    fit: ObjectFit,
    radius: f32,
}

impl RenderOnce for Picture {
    fn render(self, win: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut cache = self.photo.cache.borrow_mut();
        let entry = cache
            .entry(self.photo.path)
            .or_insert_with_key(|path| Texture {
                used: true,
                item: ImageCacheItem::new(&Resource::Path(path.clone()), cx),
                sizes: HashMap::new(),
            });
        entry.used = true;
        match entry.item.use_image(win) {
            Some(Ok(image)) => {
                let pixels = match self.photo.width {
                    Resolution::Logical(width) => {
                        ((width * win.scale_factor()).ceil() as u32).next_power_of_two()
                    }
                    Resolution::Physical(n) => n,
                };
                let displayed = if pixels > 0 {
                    if pixels < u32::from(image.size(0).width) {
                        entry
                            .sizes
                            .entry(pixels)
                            .or_insert_with(|| sleeve_texture(&image, pixels).unwrap_or(image))
                            .clone()
                    } else {
                        image
                    }
                } else {
                    image
                };
                img(displayed)
                    .size_full()
                    .object_fit(self.fit)
                    .rounded(px(self.radius))
                    .into_any_element()
            }
            // Preserve the playable face during I/O and on missing/broken files.
            _ => self.fallback.into_any_element(),
        }
    }
}

impl Photo {
    pub(super) fn or(
        &self,
        fallback: Div,
        fit: ObjectFit,
        radius: f32,
    ) -> impl IntoElement + use<> {
        Picture {
            photo: self.clone(),
            fallback,
            fit,
            radius,
        }
    }
}

impl Desktop {
    pub(crate) fn back(&self, width: f32, seat: usize) -> Div {
        table::card_back(
            width,
            seat,
            self.art.back_photo(self.art.active_back[seat], width),
        )
    }

    fn face_list(&self, cx: &mut Cx) -> impl IntoElement {
        let mut list = scroll("art-packs").gap_2().px_5().pb_3();
        let packs = std::iter::once((None, "原版卡面", "使用项目内置的卡文和图案".to_owned()))
            .chain(self.art.packs.iter().enumerate().map(|(i, pack)| {
                (
                    Some(i),
                    pack.name.as_str(),
                    ui_format!(
                        "本环境匹配 {} / {} 张",
                        "{} / {} prints matched",
                        pack.images.len(),
                        self.lib.c.cards.len()
                    ),
                )
            }));
        for (choice, name, info) in packs {
            let selected = self.art.active == choice;
            list = list.child(
                hit(cx, Cmd::ChooseArt(choice))
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_shrink_0()
                    .px_4()
                    .py_3()
                    .rounded(px(9.))
                    .border_1()
                    .bg(rgb(if selected { skin().mint } else { skin().bg }))
                    .border_color(rgb(if selected { skin().teal } else { skin().edge }))
                    .hover(|s| s.border_color(rgb(skin().teal)))
                    .child(
                        col()
                            .flex_1()
                            .child(bold(name, 15., skin().ink).truncate())
                            .child(label(info, 12., skin().slate)),
                    )
                    .child(if selected {
                        tag("已启用", skin().nav, skin().teal)
                    } else {
                        tag("启用", skin().slate, skin().raised)
                    }),
            );
        }
        list
    }

    fn back_list(&self, cx: &mut Cx) -> impl IntoElement {
        let side = self.back_side;
        let roles = match self.mode {
            Mode::Human => [self.player(), "Computer"],
            Mode::Watch => ["Computer I", "Computer II"],
            Mode::Pair => [self.player(), tr("联机对手")],
        };
        let mut seats = row().gap_2().px_5();
        for (i, role) in roles.iter().enumerate() {
            let (fg, bg) = colors(i);
            let on = side == i;
            seats = seats.child(
                hit(cx, Cmd::BackSide(i))
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if on { fg } else { skin().edge }))
                    .px_3()
                    .py_1()
                    .bg(rgb(if on { bg } else { skin().raised }))
                    .hover(move |s| s.border_color(rgb(fg)))
                    .child(self.back(28., i))
                    .child(
                        col()
                            .flex_1()
                            .child(bold(format!("P{}   ·   {role}", i + 1), 14., fg).truncate())
                            .child(label(self.art.back_name(i), 12., skin().ink).truncate()),
                    ),
            );
        }
        let mut list = scroll(format!("back-packs-{side}")).gap_2().px_5().pb_2();
        for start in (0..=self.art.backs.len()).step_by(3) {
            let mut line = row().gap_3().flex_shrink_0();
            for n in start..(start + 3).min(self.art.backs.len() + 1) {
                let choice = n.checked_sub(1);
                let name = choice.map_or("原版卡背", |i| &*self.art.backs[i].name);
                let selected = choice == self.art.active_back[side];
                let preview = table::card_back(93., side, self.art.back_photo(choice, 93.));
                line = line.child(
                    hit(cx, Cmd::ChooseBack(side, choice))
                        .flex()
                        .flex_col()
                        .items_center()
                        .w(px(191.))
                        .py_2()
                        .gap_1()
                        .rounded(px(10.))
                        .border_1()
                        .bg(rgb(if selected { skin().mint } else { skin().bg }))
                        .border_color(rgb(if selected { skin().teal } else { skin().edge }))
                        .hover(|s| s.border_color(rgb(skin().teal)))
                        .child(preview.shadow_md())
                        .child(bold(name, 14., skin().ink).max_w(px(144.)).truncate())
                        .child(if selected {
                            tag("已启用", skin().nav, skin().teal)
                        } else {
                            tag("启用", skin().slate, skin().raised)
                        }),
                );
            }
            list = list.child(line)
        }
        col().flex_1().gap_2().child(seats).child(list)
    }

    pub(super) fn art_picker(&self, tab: ArtTab, cx: &mut Cx) -> Div {
        let backs = tab == ArtTab::Backs;
        let (hint, example) = if tab == ArtTab::Interface {
            (
                "仅改变界面配色，卡面、卡背和对战背景各自独立。",
                "My Theme/theme.json",
            )
        } else if tab == ArtTab::Playmat {
            (
                "对战背景会自动裁切，建议使用 16∶9 横图。",
                "My Field/background.png",
            )
        } else if backs {
            (
                "先选上方席位，再选卡背。双方的卡背只在本机生效。",
                "My Sleeve/back.png",
            )
        } else if self.lib.region == "en" {
            ("英文环境缺图时使用原版卡面。", "My Art/en/JTG/JTG-30.png")
        } else {
            (
                "CN 环境缺图时使用原版卡面。",
                "My Art/zh-CN/CSV9.5C/CSV9.5C-023.png",
            )
        };
        col()
            .flex_1()
            .gap_3()
            .pb_5()
            .child(
                row()
                    .px_5()
                    .gap_2()
                    .children(
                        [
                            (ArtTab::Faces, "卡面"),
                            (ArtTab::Backs, "卡背"),
                            (ArtTab::Interface, "界面"),
                            (ArtTab::Playmat, "对战背景"),
                        ]
                        .map(|(t, name)| option(cx, name, Cmd::ArtMods(t), t == tab).px(px(12.))),
                    )
                    .child(spacer())
                    .child(button(cx, "刷新", Cmd::RefreshArt, Tone::Outline).h(px(31.))),
            )
            .when_some(self.notice.as_ref(), |view, (_, message)| {
                view.child(label(i18n::event(message), 13., skin().danger).mx_5())
            })
            .child(match tab {
                ArtTab::Backs => self.back_list(cx).into_any_element(),
                ArtTab::Faces => self.face_list(cx).into_any_element(),
                _ => self.style_list(tab, cx).into_any_element(),
            })
            .child(
                col()
                    .mx_5()
                    .gap_1()
                    .p_3()
                    .rounded(px(8.))
                    .bg(rgb(skin().bg))
                    .child(
                        row()
                            .child(bold(
                                match tab {
                                    ArtTab::Backs => "添加本地卡背",
                                    ArtTab::Faces => "添加本地卡图包",
                                    ArtTab::Interface => "添加界面皮肤",
                                    ArtTab::Playmat => "添加对战背景",
                                },
                                14.,
                                skin().ink,
                            ))
                            .child(spacer())
                            .child(
                                button(cx, "打开目录", Cmd::OpenArtDir(tab), Tone::Outline)
                                    .h(px(28.)),
                            ),
                    )
                    .child(label(format!("{}/{example}", tab.dir()), 13., skin().teal))
                    .child(label(
                        if tab == ArtTab::Interface {
                            "在 JSON 中设置 panel 和 teal 等十六进制颜色，保存后刷新。"
                        } else {
                            "支持 PNG、WebP、JPEG。放入后点击刷新，选择即可启用。"
                        },
                        12.,
                        skin().slate,
                    ))
                    .child(label(hint, 12., skin().muted)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("ptcg-art-{}", rand::random::<u64>()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, relative: &str) -> PathBuf {
            let path = self.0.join(DIR).join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"test").unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn sleeves_keep_a_personal_choice_across_regions_and_leave_faces_alone() {
        let base = TempDir::new();
        let user = TempDir::new();
        let project = cardlab::library::project_root();
        let en = open_library(&project, "en").unwrap();
        let zh = open_library(&project, "zh-CN").unwrap();
        let load = |lib| ArtMods::from_dirs(&base.0, &user.0, lib);
        let bundled = base.0.join(BACKS);
        let personal = user.0.join(BACKS);
        for (root, name, file) in [
            (&bundled, "Nova", "back.png"),
            (&personal, "Nova", "Back.JPG"),
            (&personal, "Blue", "back.webp"),
            (&personal, "Blue", "back.png"),
            (&personal, "Bad", "front.png"),
            (&personal, "Script", "back.svg"),
            (&personal, ".hidden", "back.png"),
        ] {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join(file), []).unwrap();
        }
        fs::write(bundled.join("default.txt"), "Nova\n").unwrap();
        fs::write(base.put("active.txt"), "Faces\n").unwrap();
        base.put("Faces/en/JTG/JTG-30.png");
        let mut art = load(&en);
        assert_eq!(art.backs.len(), 2);
        assert_eq!(art.active_back, [Some(1), Some(1)]);
        assert_eq!(&*art.backs[1].path, personal.join("Nova/Back.JPG"));
        assert_eq!(&*art.backs[0].path, personal.join("Blue/back.png"));
        art.choose_back(&user.0, 0, Some(0)).unwrap();
        assert!(art.choose_back(&user.0, 0, Some(99)).is_err());
        let mut other = load(&zh);
        assert_eq!(other.active_back, [Some(0), Some(1)]);
        assert_eq!(other.active, Some(0));
        other.choose(&user.0, None).unwrap();
        assert_eq!(load(&en).active_back, [Some(0), Some(1)]);
        other.choose_back(&user.0, 1, None).unwrap();
        assert_eq!(load(&en).active_back, [Some(0), None]);
        fs::remove_file(personal.join("seats.json")).unwrap();
        fs::write(personal.join(ACTIVE), "Blue").unwrap();
        assert_eq!(load(&en).active_back, [Some(0), Some(0)]);
        for invalid in ["../Nova", "unknown"] {
            fs::write(personal.join(ACTIVE), invalid).unwrap();
            assert_eq!(load(&en).active_back, [None, None]);
        }
        assert_eq!(
            fs::read_to_string(bundled.join("default.txt")).unwrap(),
            "Nova\n"
        );
    }

    #[test]
    fn exact_match_requires_set_and_number_and_prefers_png() {
        let root = TempDir::new();
        let dir = root.0.join(DIR).join("pack/zh-CN");
        let index = HashMap::from([(("CSV9.5C", "CSV9.5C-023"), 7)]);
        for path in [
            "pack/zh-CN/CSV9.5C/CSV9.5C-23.png",
            "pack/zh-CN/CSV9.5C/CSV9.5C-023.svg",
            "pack/zh-CN/CSV9C/CSV9.5C-023.webp",
            "pack/en/CSV9.5C/CSV9.5C-023.png",
        ] {
            root.put(path);
        }
        let scan = || Pack::scan("pack".into(), &dir, &index);
        assert!(scan().images.is_empty());
        let webp = root.put("pack/zh-CN/CSV9.5C/CSV9.5C-023.WEBP");
        assert_eq!(scan().images[&7].as_ref(), webp);
        let png = root.put("pack/zh-CN/CSV9.5C/CSV9.5C-023.png");
        assert_eq!(scan().images[&7].as_ref(), png);
        fs::remove_file(png).unwrap();
        assert_eq!(scan().images[&7].as_ref(), webp);
    }

    #[test]
    fn personal_mod_settings_are_independent_of_the_installed_bundle() {
        let bundled = TempDir::new();
        let user = TempDir::new();
        let lib = open_library(&cardlab::library::project_root(), "en").unwrap();
        let load = || ArtMods::from_dirs(&bundled.0, &user.0, &lib);
        let original = bundled.put("active.txt");
        fs::write(&original, "实卡\n").unwrap();
        bundled.put("实卡/en/JTG/JTG-30.png");
        let mut packs = load();
        assert!(packs.enabled());
        packs.choose(&user.0, None).unwrap();
        assert!(!load().enabled());
        user.put("Custom/en/JTG/JTG-30.png");
        let mut updated = load();
        assert_eq!(updated.packs.len(), 2);
        updated.choose(&user.0, Some(0)).unwrap();
        assert_eq!(load().active, Some(0));
        assert_eq!(fs::read_to_string(original).unwrap(), "实卡\n");
    }

    #[test]
    fn selection_survives_restart_and_language_change_but_not_a_missing_pack() {
        let root = TempDir::new();
        let project = cardlab::library::project_root();
        let zh = open_library(&project, "zh-CN").unwrap();
        let en = open_library(&project, "en").unwrap();
        let open = |lib| ArtMods::open(&root.0, lib);
        assert!(!open(&zh).enabled());
        root.put(".install-unfinished/en/JTG/JTG-30.png");
        for lib in [&zh, &en] {
            let p = lib.c.printing(0).unwrap();
            root.put(&format!(
                "实卡/{}/{}/{}.jpg",
                lib.region, p.set_code, p.official_id
            ));
        }
        let mut mods = open(&zh);
        assert_eq!(mods.packs.len(), 1);
        assert!(mods.photo(0).is_none());
        mods.choose(&root.0, Some(0)).unwrap();
        root.put("A-new/en/JTG/JTG-30.png");
        for lib in [&zh, &en] {
            let mods = open(lib);
            assert_eq!(mods.active, Some(1));
            assert!(
                mods.photo(0)
                    .unwrap()
                    .path
                    .starts_with(root.0.join(DIR).join("实卡").join(lib.region))
            );
            assert!(mods.photo(1).is_none());
        }
        mods.choose(&root.0, None).unwrap();
        assert!(!open(&en).enabled());
        mods.choose(&root.0, Some(0)).unwrap();
        fs::remove_dir_all(root.0.join(DIR).join("实卡")).unwrap();
        assert!(!open(&zh).enabled());
        fs::write(root.0.join(DIR).join(ACTIVE), "../A-new").unwrap();
        assert!(!open(&en).enabled());
    }

    #[test]
    fn subway_20_pack_covers_every_card_and_deck() {
        let project = cardlab::library::project_root();
        let lib = open_library(&project, "zh-CN-20.0").unwrap();
        assert_eq!(lib.c.coverage()["playable"], 2775);
        assert!(
            lib.entries
                .iter()
                .filter(|e| !e.custom && !matches!(e.group.as_str(), "新手预组" | "示例卡组" | "福州赛事"))
                .count()
                == 125
        );
        let mods = ArtMods::open(&project, &lib);
        let pack = mods
            .packs
            .iter()
            .find(|p| p.name == "20.0官方卡图")
            .expect("20.0官方卡图 pack present");
        let missing: Vec<_> = (0..lib.c.cards.len())
            .filter(|&i| !pack.images.contains_key(&i))
            .filter_map(|i| lib.c.printing(i).map(|p| format!("{}/{}", p.set_code, p.official_id)))
            .collect();
        assert!(
            missing.is_empty(),
            "missing {} printings, first 10: {:?}",
            missing.len(),
            &missing[..missing.len().min(10)]
        );
    }
}
