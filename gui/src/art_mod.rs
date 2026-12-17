//! Local, data-only artwork packs. Only exact printings in the current library
//! can be displayed. The engine, saved decks and generated SVGs stay independent.
use super::*;
use cardlab::library::user_root;
use gpui::{Div, ImageCacheItem, ObjectFit, RenderOnce, Resource, StyledImage, img};
use std::{cell::RefCell, collections::HashMap, fs, path::Path, rc::Rc, sync::Arc};

const DIR: &str = "mods/card-art";
const ACTIVE: &str = "active.txt";

struct Pack {
    name: String,
    images: HashMap<usize, Arc<Path>>,
}

fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

fn folders(dir: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    entries(dir).filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        (entry.file_type().ok()?.is_dir() && !name.starts_with('.') && name.trim() == name)
            .then(|| (name, entry.path()))
    })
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
    packs: Vec<Pack>,
    active: Option<usize>,
    cache: Rc<RefCell<Cache>>,
}

impl ArtMods {
    pub(super) fn open(root: &Path, lib: &Library) -> Self {
        Self::from_dirs(&root.join(DIR), &user_root(root).join(DIR), lib)
    }

    fn from_dirs(bundled: &Path, personal: &Path, lib: &Library) -> Self {
        if !bundled.is_dir() && !personal.is_dir() {
            return Self::default();
        }
        let index = (0..lib.c.cards.len())
            .filter_map(|i| {
                let p = lib.c.printing(i)?;
                Some(((p.set_code.as_str(), p.official_id.as_str()), i))
            })
            .collect();
        let mut dirs = folders(bundled).collect::<std::collections::BTreeMap<_, _>>();
        if personal != bundled {
            dirs.extend(folders(personal));
        }
        let packs: Vec<_> = dirs
            .into_iter()
            .map(|(name, path)| Pack::scan(name, &path.join(lib.region), &index))
            .collect();
        // An empty personal selection explicitly disables the default pack.
        let saved = fs::read_to_string(personal.join(ACTIVE))
            .or_else(|_| fs::read_to_string(bundled.join(ACTIVE)))
            .unwrap_or_default();
        let active = packs.iter().position(|pack| pack.name == saved.trim());
        Self {
            packs,
            active,
            ..Self::default()
        }
    }

    pub(super) fn open_folder(root: &Path, cx: &App) -> Result<(), String> {
        let dir = user_root(root).join(DIR);
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建卡图目录：{e}"))?;
        cx.open_with_system(&dir);
        Ok(())
    }

    pub(super) fn enabled(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn choose(&mut self, root: &Path, choice: Option<usize>) -> Result<(), String> {
        let name = match choice {
            Some(i) => &self.packs.get(i).ok_or("卡图包已变更，请刷新")?.name,
            None => "",
        };
        let dir = user_root(root).join(DIR);
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join(ACTIVE), format!("{name}\n")))
            .map_err(|e| format!("无法保存卡图设置：{e}"))?;
        self.active = choice;
        Ok(())
    }

    pub(super) fn photo(&self, id: usize) -> Option<Photo> {
        let path = self.packs.get(self.active?)?.images.get(&id)?;
        Some(Photo {
            path: path.clone(),
            cache: self.cache.clone(),
        })
    }

    // Drop textures after they leave the current view. Keeping every page of
    // full-resolution pictures resident would consume many GB in the editor.
    pub(super) fn sweep(&self, clear: bool, win: &mut Window, cx: &mut App) {
        self.cache.borrow_mut().retain(|_, (used, item)| {
            if !clear && std::mem::take(used) {
                return true;
            }
            if let Some(Ok(image)) = item.get() {
                cx.drop_image(image, Some(win))
            }
            false
        });
    }
}

type Cache = HashMap<Arc<Path>, (bool, ImageCacheItem)>;

#[derive(Clone)]
pub(super) struct Photo {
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
        let (used, item) = cache.entry(self.photo.path).or_insert_with_key(|path| {
            (true, ImageCacheItem::new(&Resource::Path(path.clone()), cx))
        });
        *used = true;
        match item.use_image(win) {
            Some(Ok(image)) => img(image)
                .size_full()
                .object_fit(self.fit)
                .rounded(px(self.radius))
                .into_any_element(),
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
    pub(super) fn art_picker(&self, cx: &mut Cx) -> Div {
        let mut list = scroll("art-packs").gap_2().px_5().pb_3();
        let packs = std::iter::once((None, "原版卡面", "使用项目内置的卡文和图案".to_owned()))
            .chain(self.art.packs.iter().enumerate().map(|(i, pack)| {
                (
                    Some(i),
                    pack.name.as_str(),
                    format!(
                        "本环境匹配 {} / {} 张",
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
                    .bg(rgb(if selected { MINT } else { BG }))
                    .border_color(rgb(if selected { TEAL } else { EDGE }))
                    .hover(|s| s.border_color(rgb(TEAL)))
                    .child(
                        col()
                            .flex_1()
                            .child(bold(name, 15., INK).truncate())
                            .child(label(info, 12., SLATE)),
                    )
                    .child(if selected {
                        tag("已启用", NAV, TEAL)
                    } else {
                        tag("启用", SLATE, RAISED)
                    }),
            );
        }
        col()
            .flex_1()
            .gap_3()
            .pb_5()
            .child(
                row()
                    .px_5()
                    .gap_2()
                    .child(tag(
                        if self.lib.region == "en" {
                            "英文"
                        } else {
                            "简中"
                        },
                        TEAL,
                        MINT,
                    ))
                    .child(label("切换立即生效，缺图时使用原版。", 13., SLATE))
                    .child(spacer())
                    .child(button(cx, "刷新", Cmd::RefreshArt, Tone::Outline)),
            )
            .when_some(self.notice.as_ref(), |view, (_, message)| {
                view.child(label(message, 13., DANGER).mx_5())
            })
            .child(list)
            .child(
                col()
                    .mx_5()
                    .gap_1()
                    .p_3()
                    .rounded(px(8.))
                    .bg(rgb(BG))
                    .child(
                        row()
                            .child(bold("添加本地卡图包", 13., INK))
                            .child(spacer())
                            .child(
                                button(cx, "打开目录", Cmd::OpenArtDir, Tone::Outline).h(px(28.)),
                            ),
                    )
                    .child(label(
                        "将卡图包放入 mods/card-art/，点击刷新后启用。",
                        13.,
                        SLATE,
                    ))
                    .child(label(
                        if self.lib.region == "en" {
                            "示例　我的卡图/en/JTG/JTG-30.png"
                        } else {
                            "示例　我的卡图/zh-CN/CSV9.5C/CSV9.5C-023.png"
                        },
                        12.,
                        MUTED,
                    ))
                    .child(label("支持 PNG、WebP、JPEG。只影响本机显示。", 12., MUTED)),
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
        let load = || ArtMods::from_dirs(&bundled.0.join(DIR), &user.0.join(DIR), &lib);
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
}
