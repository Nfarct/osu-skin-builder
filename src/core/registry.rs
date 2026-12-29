use crate::core::model::{AssetKind, Category, ImportedSkin, Project, SkinFile};

pub const INI_GENERAL: &str = "ini.general";
pub const INI_COLOURS: &str = "ini.colours";
pub const INI_HIT_CIRCLE: &str = "ini.hitcircle";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    Single,
    Animated,
    Digits,
    IniGeneral,
    IniColours,
    IniHitCircle,
}

#[derive(Debug, Clone, Copy)]
pub struct KnownElement {
    pub id: &'static str,
    pub label: &'static str,
    pub file_pattern: &'static str,
    pub match_name: &'static str,
    pub category: Category,
    pub kind: ElementKind,
    pub asset_kind: AssetKind,
}

const fn image(
    id: &'static str,
    label: &'static str,
    file_pattern: &'static str,
    category: Category,
) -> KnownElement {
    KnownElement {
        id,
        label,
        file_pattern,
        match_name: id,
        category,
        kind: ElementKind::Single,
        asset_kind: AssetKind::Image,
    }
}

const fn named(
    id: &'static str,
    label: &'static str,
    file_pattern: &'static str,
    match_name: &'static str,
    category: Category,
    kind: ElementKind,
) -> KnownElement {
    KnownElement {
        id,
        label,
        file_pattern,
        match_name,
        category,
        kind,
        asset_kind: AssetKind::Image,
    }
}

const fn animated(
    id: &'static str,
    label: &'static str,
    file_pattern: &'static str,
    category: Category,
) -> KnownElement {
    named(id, label, file_pattern, id, category, ElementKind::Animated)
}

const fn audio(id: &'static str, label: &'static str) -> KnownElement {
    KnownElement {
        id,
        label,
        file_pattern: "{wav, ogg, mp3}",
        match_name: id,
        category: Category::Hitsounds,
        kind: ElementKind::Single,
        asset_kind: AssetKind::Audio,
    }
}

pub static REGISTRY: &[KnownElement] = &[
    image(
        "hitcircle",
        "Hitcircle",
        "hitcircle.png",
        Category::Gameplay,
    ),
    image(
        "hitcircleoverlay",
        "Hitcircle overlay",
        "hitcircleoverlay.png",
        Category::Gameplay,
    ),
    image(
        "approachcircle",
        "Approach circle",
        "approachcircle.png",
        Category::Gameplay,
    ),
    image(
        "sliderbody",
        "Slider body",
        "sliderbody.png",
        Category::Gameplay,
    ),
    animated(
        "sliderb",
        "Slider ball",
        "sliderb0…N.png",
        Category::Gameplay,
    ),
    animated(
        "sliderfollowcircle",
        "Follow circle",
        "sliderfollowcircle-0…N.png",
        Category::Gameplay,
    ),
    image(
        "reversearrow",
        "Reverse arrow",
        "reversearrow.png",
        Category::Gameplay,
    ),
    image(
        "sliderscorepoint",
        "Slider score point",
        "sliderscorepoint.png",
        Category::Gameplay,
    ),
    image(
        "sliderstartcircle",
        "Slider start circle",
        "sliderstartcircle.png",
        Category::Gameplay,
    ),
    image(
        "sliderstartcircleoverlay",
        "Slider start overlay",
        "sliderstartcircleoverlay.png",
        Category::Gameplay,
    ),
    image(
        "sliderendcircle",
        "Slider end circle",
        "sliderendcircle.png",
        Category::Gameplay,
    ),
    image(
        "sliderendcircleoverlay",
        "Slider end overlay",
        "sliderendcircleoverlay.png",
        Category::Gameplay,
    ),
    animated(
        "followpoint",
        "Follow point",
        "followpoint-0…N.png",
        Category::Gameplay,
    ),
    animated("hit0", "Miss", "hit0-0…N.png", Category::Gameplay),
    animated("hit50", "Hit 50", "hit50-0…N.png", Category::Gameplay),
    animated("hit100", "Hit 100", "hit100-0…N.png", Category::Gameplay),
    animated(
        "hit100k",
        "Hit 100 katu",
        "hit100k-0…N.png",
        Category::Gameplay,
    ),
    animated("hit300", "Hit 300", "hit300-0…N.png", Category::Gameplay),
    animated(
        "hit300k",
        "Hit 300 katu",
        "hit300k-0…N.png",
        Category::Gameplay,
    ),
    animated(
        "hit300g",
        "Hit 300 geki",
        "hit300g-0…N.png",
        Category::Gameplay,
    ),
    image("lighting", "Lighting", "lighting.png", Category::Gameplay),
    audio("combobreak", "Combo break"),
    image(
        "inputoverlay-key",
        "Input overlay key",
        "inputoverlay-key.png",
        Category::Gameplay,
    ),
    image(
        "spinner-background",
        "Spinner background",
        "spinner-background.png",
        Category::Spinner,
    ),
    image(
        "spinner-circle",
        "Spinner circle",
        "spinner-circle.png",
        Category::Spinner,
    ),
    image(
        "spinner-metre",
        "Spinner metre",
        "spinner-metre.png",
        Category::Spinner,
    ),
    image(
        "spinner-approachcircle",
        "Spinner approach",
        "spinner-approachcircle.png",
        Category::Spinner,
    ),
    image(
        "spinner-rpm",
        "Spinner RPM",
        "spinner-rpm.png",
        Category::Spinner,
    ),
    image(
        "spinner-osu",
        "Spinner osu!",
        "spinner-osu.png",
        Category::Spinner,
    ),
    animated(
        "spinner-spin",
        "Spinner spin",
        "spinner-spin-0…N.png",
        Category::Spinner,
    ),
    image(
        "spinner-clear",
        "Spinner clear",
        "spinner-clear.png",
        Category::Spinner,
    ),
    image("cursor", "Cursor", "cursor.png", Category::Cursor),
    image(
        "cursortrail",
        "Cursor trail",
        "cursortrail.png",
        Category::Cursor,
    ),
    image(
        "cursormiddle",
        "Cursor middle",
        "cursormiddle.png",
        Category::Cursor,
    ),
    image(
        "cursorripple",
        "Cursor ripple",
        "cursorripple.png",
        Category::Cursor,
    ),
    image("star2", "Star", "star2.png", Category::Cursor),
    audio("normal-hitnormal", "Normal hitnormal"),
    audio("normal-hitwhistle", "Normal hitwhistle"),
    audio("normal-hitfinish", "Normal hitfinish"),
    audio("normal-hitclap", "Normal hitclap"),
    audio("normal-slidertick", "Normal slidertick"),
    audio("normal-sliderslide", "Normal sliderslide"),
    audio("normal-sliderwhistle", "Normal sliderwhistle"),
    audio("soft-hitnormal", "Soft hitnormal"),
    audio("soft-hitwhistle", "Soft hitwhistle"),
    audio("soft-hitfinish", "Soft hitfinish"),
    audio("soft-hitclap", "Soft hitclap"),
    audio("soft-slidertick", "Soft slidertick"),
    audio("soft-sliderslide", "Soft sliderslide"),
    audio("drum-hitnormal", "Drum hitnormal"),
    audio("drum-hitwhistle", "Drum hitwhistle"),
    audio("drum-hitfinish", "Drum hitfinish"),
    audio("drum-hitclap", "Drum hitclap"),
    audio("drum-slidertick", "Drum slidertick"),
    audio("drum-sliderslide", "Drum sliderslide"),
    audio("sectionpass", "Section pass"),
    audio("sectionfail", "Section fail"),
    animated(
        "menu-back",
        "Menu back",
        "menu-back-0…N.png",
        Category::Menu,
    ),
    animated(
        "menu-background",
        "Menu background",
        "menu-background-0…N.png",
        Category::Menu,
    ),
    animated("logo", "osu! logo", "logo-0…N.png", Category::Menu),
    image("menu-snow", "Menu snow", "menu-snow.png", Category::Menu),
    image(
        "menu-button-background",
        "Menu button background",
        "menu-button-background.png",
        Category::Menu,
    ),
    image(
        "welcome_text",
        "Welcome text",
        "welcome_text.png",
        Category::Menu,
    ),
    audio("heartbeat", "Heartbeat"),
    audio("seeya", "Seeya"),
    audio("welcome", "Welcome"),
    image(
        "selection-mode",
        "Mode button",
        "selection-mode.png",
        Category::SongSelect,
    ),
    image(
        "selection-mods",
        "Mods button",
        "selection-mods.png",
        Category::SongSelect,
    ),
    image(
        "selection-random",
        "Random button",
        "selection-random.png",
        Category::SongSelect,
    ),
    image(
        "selection-options",
        "Options button",
        "selection-options.png",
        Category::SongSelect,
    ),
    image(
        "selection-tab",
        "Song tab",
        "selection-tab.png",
        Category::SongSelect,
    ),
    image(
        "song-panel",
        "Song panel",
        "song-panel.png",
        Category::SongSelect,
    ),
    image("star", "Difficulty star", "star.png", Category::SongSelect),
    image(
        "ranking-panel",
        "Ranking panel",
        "ranking-panel.png",
        Category::Results,
    ),
    image(
        "ranking-title",
        "Ranking title",
        "ranking-title.png",
        Category::Results,
    ),
    image(
        "ranking-graph",
        "Ranking graph",
        "ranking-graph.png",
        Category::Results,
    ),
    image(
        "ranking-perfect",
        "Perfect",
        "ranking-perfect.png",
        Category::Results,
    ),
    image("ranking-A", "Rank A", "ranking-A.png", Category::Results),
    image("ranking-B", "Rank B", "ranking-B.png", Category::Results),
    image("ranking-C", "Rank C", "ranking-C.png", Category::Results),
    image("ranking-D", "Rank D", "ranking-D.png", Category::Results),
    image("ranking-S", "Rank S", "ranking-S.png", Category::Results),
    image("ranking-SH", "Rank SH", "ranking-SH.png", Category::Results),
    image("ranking-X", "Rank X", "ranking-X.png", Category::Results),
    image("ranking-XH", "Rank XH", "ranking-XH.png", Category::Results),
    image(
        "pause-overlay",
        "Pause overlay",
        "pause-overlay.png",
        Category::PauseFail,
    ),
    image(
        "fail-overlay",
        "Fail overlay",
        "fail-overlay.png",
        Category::PauseFail,
    ),
    image("pause-back", "Back", "pause-back.png", Category::PauseFail),
    image(
        "pause-continue",
        "Continue",
        "pause-continue.png",
        Category::PauseFail,
    ),
    image(
        "pause-retry",
        "Retry",
        "pause-retry.png",
        Category::PauseFail,
    ),
    image("pause-quit", "Quit", "pause-quit.png", Category::PauseFail),
    image(
        "fail-background",
        "Fail background",
        "fail-background.png",
        Category::PauseFail,
    ),
    image(
        "selection-mod-easy",
        "Easy",
        "selection-mod-easy.png",
        Category::Mods,
    ),
    image(
        "selection-mod-nofail",
        "No Fail",
        "selection-mod-nofail.png",
        Category::Mods,
    ),
    image(
        "selection-mod-halftime",
        "Half Time",
        "selection-mod-halftime.png",
        Category::Mods,
    ),
    image(
        "selection-mod-hardrock",
        "Hard Rock",
        "selection-mod-hardrock.png",
        Category::Mods,
    ),
    image(
        "selection-mod-suddendeath",
        "Sudden Death",
        "selection-mod-suddendeath.png",
        Category::Mods,
    ),
    image(
        "selection-mod-perfect",
        "Perfect",
        "selection-mod-perfect.png",
        Category::Mods,
    ),
    image(
        "selection-mod-doubletime",
        "Double Time",
        "selection-mod-doubletime.png",
        Category::Mods,
    ),
    image(
        "selection-mod-nightcore",
        "Nightcore",
        "selection-mod-nightcore.png",
        Category::Mods,
    ),
    image(
        "selection-mod-hidden",
        "Hidden",
        "selection-mod-hidden.png",
        Category::Mods,
    ),
    image(
        "selection-mod-fadein",
        "Fade In",
        "selection-mod-fadein.png",
        Category::Mods,
    ),
    image(
        "selection-mod-flashlight",
        "Flashlight",
        "selection-mod-flashlight.png",
        Category::Mods,
    ),
    image(
        "selection-mod-relax",
        "Relax",
        "selection-mod-relax.png",
        Category::Mods,
    ),
    image(
        "selection-mod-autopilot",
        "Autopilot",
        "selection-mod-autopilot.png",
        Category::Mods,
    ),
    image(
        "selection-mod-spunout",
        "Spun Out",
        "selection-mod-spunout.png",
        Category::Mods,
    ),
    image(
        "selection-mod-autoplay",
        "Autoplay",
        "selection-mod-autoplay.png",
        Category::Mods,
    ),
    image(
        "selection-mod-cinema",
        "Cinema",
        "selection-mod-cinema.png",
        Category::Mods,
    ),
    image(
        "selection-mod-target",
        "Target",
        "selection-mod-target.png",
        Category::Mods,
    ),
    image(
        "selection-mod-scorev2",
        "Score V2",
        "selection-mod-scorev2.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key1",
        "Key 1",
        "selection-mod-key1.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key2",
        "Key 2",
        "selection-mod-key2.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key3",
        "Key 3",
        "selection-mod-key3.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key4",
        "Key 4",
        "selection-mod-key4.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key5",
        "Key 5",
        "selection-mod-key5.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key6",
        "Key 6",
        "selection-mod-key6.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key7",
        "Key 7",
        "selection-mod-key7.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key8",
        "Key 8",
        "selection-mod-key8.png",
        Category::Mods,
    ),
    image(
        "selection-mod-key9",
        "Key 9",
        "selection-mod-key9.png",
        Category::Mods,
    ),
    image(
        "selection-mod-keycoop",
        "Key Co-op",
        "selection-mod-keycoop.png",
        Category::Mods,
    ),
    image(
        "selection-mod-mirror",
        "Mirror",
        "selection-mod-mirror.png",
        Category::Mods,
    ),
    image(
        "selection-mod-random",
        "Random",
        "selection-mod-random.png",
        Category::Mods,
    ),
    named(
        "default",
        "Default digits",
        "default-0…9.png",
        "default",
        Category::Numbers,
        ElementKind::Digits,
    ),
    named(
        "score",
        "Score digits",
        "score-0…9.png",
        "score",
        Category::Numbers,
        ElementKind::Digits,
    ),
    named(
        "combo",
        "Combo digits",
        "combo-0…9.png",
        "combo",
        Category::Numbers,
        ElementKind::Digits,
    ),
    image(
        "score-comma",
        "Score comma",
        "score-comma.png",
        Category::Numbers,
    ),
    image("score-dot", "Score dot", "score-dot.png", Category::Numbers),
    image(
        "score-percent",
        "Score percent",
        "score-percent.png",
        Category::Numbers,
    ),
    image(
        "score-x",
        "Score multiplier",
        "score-x.png",
        Category::Numbers,
    ),
    image(
        "taikohitcircle",
        "Taiko hitcircle",
        "taikohitcircle.png",
        Category::Taiko,
    ),
    image(
        "taikohitcircleoverlay",
        "Taiko overlay",
        "taikohitcircleoverlay.png",
        Category::Taiko,
    ),
    animated(
        "taiko-hit0",
        "Taiko miss",
        "taiko-hit0-0…N.png",
        Category::Taiko,
    ),
    animated(
        "taiko-hit100",
        "Taiko hit 100",
        "taiko-hit100-0…N.png",
        Category::Taiko,
    ),
    animated(
        "taiko-hit300",
        "Taiko hit 300",
        "taiko-hit300-0…N.png",
        Category::Taiko,
    ),
    image(
        "taiko-bar-left",
        "Taiko bar left",
        "taiko-bar-left.png",
        Category::Taiko,
    ),
    image(
        "taiko-bar-right",
        "Taiko bar right",
        "taiko-bar-right.png",
        Category::Taiko,
    ),
    image(
        "taiko-drum",
        "Taiko drum",
        "taiko-drum.png",
        Category::Taiko,
    ),
    animated(
        "taiko-roll-middle",
        "Taiko roll middle",
        "taiko-roll-middle-0…N.png",
        Category::Taiko,
    ),
    image(
        "taiko-roll-end",
        "Taiko roll end",
        "taiko-roll-end.png",
        Category::Taiko,
    ),
    image("fruit-apple", "Apple", "fruit-apple.png", Category::Catch),
    image(
        "fruit-apple-overlay",
        "Apple overlay",
        "fruit-apple-overlay.png",
        Category::Catch,
    ),
    image(
        "fruit-orange",
        "Orange",
        "fruit-orange.png",
        Category::Catch,
    ),
    image(
        "fruit-orange-overlay",
        "Orange overlay",
        "fruit-orange-overlay.png",
        Category::Catch,
    ),
    image("fruit-pear", "Pear", "fruit-pear.png", Category::Catch),
    image(
        "fruit-pear-overlay",
        "Pear overlay",
        "fruit-pear-overlay.png",
        Category::Catch,
    ),
    image(
        "fruit-grapes",
        "Grapes",
        "fruit-grapes.png",
        Category::Catch,
    ),
    image(
        "fruit-grapes-overlay",
        "Grapes overlay",
        "fruit-grapes-overlay.png",
        Category::Catch,
    ),
    image(
        "fruit-bananas",
        "Bananas",
        "fruit-bananas.png",
        Category::Catch,
    ),
    image(
        "fruit-bananas-overlay",
        "Bananas overlay",
        "fruit-bananas-overlay.png",
        Category::Catch,
    ),
    image(
        "fruit-catcher",
        "Catcher",
        "fruit-catcher.png",
        Category::Catch,
    ),
    image(
        "fruit-catcher-idle",
        "Catcher idle",
        "fruit-catcher-idle.png",
        Category::Catch,
    ),
    image(
        "fruit-catcher-kiai",
        "Catcher kiai",
        "fruit-catcher-kiai.png",
        Category::Catch,
    ),
    image(
        "fruit-catcher-fail",
        "Catcher fail",
        "fruit-catcher-fail.png",
        Category::Catch,
    ),
    image("fruit-drop", "Drop", "fruit-drop.png", Category::Catch),
    image(
        "fruit-drop-overlay",
        "Drop overlay",
        "fruit-drop-overlay.png",
        Category::Catch,
    ),
    image(
        "mania-hit0",
        "Mania miss",
        "mania-hit0.png",
        Category::Mania,
    ),
    image(
        "mania-hit50",
        "Mania hit 50",
        "mania-hit50.png",
        Category::Mania,
    ),
    image(
        "mania-hit100",
        "Mania hit 100",
        "mania-hit100.png",
        Category::Mania,
    ),
    image(
        "mania-hit200",
        "Mania hit 200",
        "mania-hit200.png",
        Category::Mania,
    ),
    image(
        "mania-hit300",
        "Mania hit 300",
        "mania-hit300.png",
        Category::Mania,
    ),
    image(
        "mania-hit300g",
        "Mania hit 300g",
        "mania-hit300g.png",
        Category::Mania,
    ),
    image(
        "mania-key1",
        "Mania key 1",
        "mania-key1.png",
        Category::Mania,
    ),
    image(
        "mania-key2",
        "Mania key 2",
        "mania-key2.png",
        Category::Mania,
    ),
    image(
        "mania-keyS",
        "Mania special key",
        "mania-keyS.png",
        Category::Mania,
    ),
    image(
        "mania-note1",
        "Mania note 1",
        "mania-note1.png",
        Category::Mania,
    ),
    image(
        "mania-note2",
        "Mania note 2",
        "mania-note2.png",
        Category::Mania,
    ),
    image(
        "mania-noteS",
        "Mania special note",
        "mania-noteS.png",
        Category::Mania,
    ),
    image(
        "mania-note1H",
        "Mania hold 1",
        "mania-note1H.png",
        Category::Mania,
    ),
    image(
        "mania-note2H",
        "Mania hold 2",
        "mania-note2H.png",
        Category::Mania,
    ),
    image(
        "mania-noteSH",
        "Mania special hold",
        "mania-noteSH.png",
        Category::Mania,
    ),
    image(
        "mania-note1L",
        "Mania long note 1",
        "mania-note1L.png",
        Category::Mania,
    ),
    image(
        "mania-note2L",
        "Mania long note 2",
        "mania-note2L.png",
        Category::Mania,
    ),
    image(
        "mania-noteSL",
        "Mania special long note",
        "mania-noteSL.png",
        Category::Mania,
    ),
    image(
        "mania-stage-left",
        "Mania stage left",
        "mania-stage-left.png",
        Category::Mania,
    ),
    image(
        "mania-stage-right",
        "Mania stage right",
        "mania-stage-right.png",
        Category::Mania,
    ),
    image(
        "mania-stage-bottom",
        "Mania stage bottom",
        "mania-stage-bottom.png",
        Category::Mania,
    ),
    image(
        "mania-stage-light",
        "Mania stage light",
        "mania-stage-light.png",
        Category::Mania,
    ),
    image(
        "mania-stage-hint",
        "Mania stage hint",
        "mania-stage-hint.png",
        Category::Mania,
    ),
    KnownElement {
        id: INI_GENERAL,
        label: "Основной skin.ini",
        file_pattern: "skin.ini",
        match_name: "skin",
        category: Category::SkinIni,
        kind: ElementKind::IniGeneral,
        asset_kind: AssetKind::Ini,
    },
    KnownElement {
        id: INI_COLOURS,
        label: "Combo colours",
        file_pattern: "[Colours] Combo1…N",
        match_name: "skin",
        category: Category::SkinIni,
        kind: ElementKind::IniColours,
        asset_kind: AssetKind::Ini,
    },
    KnownElement {
        id: INI_HIT_CIRCLE,
        label: "Настройки hitcircle",
        file_pattern: "HitCirclePrefix, HitCircleOverlap",
        match_name: "skin",
        category: Category::SkinIni,
        kind: ElementKind::IniHitCircle,
        asset_kind: AssetKind::Ini,
    },
];

#[derive(Debug, Default)]
pub struct ResolvedAssets<'a> {
    pub files: Vec<&'a SkinFile>,
    pub available: bool,
    pub complete: bool,
    pub has_hd: bool,
    pub frame_count: usize,
}

pub fn elements_in(category: Category) -> impl Iterator<Item = &'static KnownElement> {
    REGISTRY
        .iter()
        .filter(move |element| element.category == category)
}

pub fn element_by_id(id: &str) -> Option<&'static KnownElement> {
    REGISTRY.iter().find(|element| element.id == id)
}

pub fn resolve<'a>(skin: &'a ImportedSkin, element: &KnownElement) -> ResolvedAssets<'a> {
    if matches!(
        element.kind,
        ElementKind::IniGeneral | ElementKind::IniColours | ElementKind::IniHitCircle
    ) {
        let available = match element.kind {
            ElementKind::IniGeneral => skin.ini.is_some(),
            ElementKind::IniColours => skin
                .ini
                .as_ref()
                .is_some_and(|ini| !ini.combo_colours.is_empty()),
            ElementKind::IniHitCircle => skin.ini.as_ref().is_some_and(|ini| {
                ini.hit_circle_prefix.is_some() || ini.hit_circle_overlap.is_some()
            }),
            _ => false,
        };
        return ResolvedAssets {
            available,
            complete: available,
            ..Default::default()
        };
    }

    let mut files: Vec<&SkinFile> = skin
        .files
        .iter()
        .filter(|file| file.kind == element.asset_kind)
        .filter(|file| {
            file.animation_base
                .as_deref()
                .is_some_and(|base| base.eq_ignore_ascii_case(element.match_name))
        })
        .filter(|file| match element.kind {
            ElementKind::Single => file.frame_index.is_none(),
            ElementKind::Digits => file.frame_index.is_some_and(|index| index <= 9),
            ElementKind::Animated => true,
            _ => false,
        })
        .collect();
    files.sort_by_key(|file| {
        (
            file.is_hd,
            file.frame_index.unwrap_or(0),
            &file.relative_path,
        )
    });

    let has_hd = files.iter().any(|file| file.is_hd);
    let frame_count = files.iter().filter(|file| !file.is_hd).count();
    let available = !files.is_empty();
    let complete = match element.kind {
        ElementKind::Digits => [false, true].into_iter().any(|hd| {
            (0..=9).all(|digit| {
                files
                    .iter()
                    .any(|file| file.is_hd == hd && file.frame_index == Some(digit))
            })
        }),
        ElementKind::Animated => {
            let mut frames: Vec<u32> = files
                .iter()
                .filter(|file| !file.is_hd)
                .filter_map(|file| file.frame_index)
                .collect();
            frames.sort_unstable();
            frames.dedup();
            frames.is_empty()
                || frames.first().is_some_and(|first| {
                    *first == 0
                        && frames
                            .iter()
                            .enumerate()
                            .all(|(i, frame)| *frame == i as u32)
                })
        }
        _ => available,
    };

    ResolvedAssets {
        files,
        available,
        complete,
        has_hd,
        frame_count,
    }
}

pub fn preferred_files<'a>(skin: &'a ImportedSkin, element: &KnownElement) -> Vec<&'a SkinFile> {
    preferred_files_hd(skin, element, true)
}

/// Gameplay preview matches osu!stable with HighResolution off: 1x files first, `@2x` only as fallback.
pub fn preview_files<'a>(skin: &'a ImportedSkin, element: &KnownElement) -> Vec<&'a SkinFile> {
    preferred_files_hd(skin, element, false)
}

fn preferred_files_hd<'a>(
    skin: &'a ImportedSkin,
    element: &KnownElement,
    prefer_hd: bool,
) -> Vec<&'a SkinFile> {
    let files = resolve(skin, element).files;
    let normal: Vec<_> = files.iter().copied().filter(|file| !file.is_hd).collect();
    let hd: Vec<_> = files.iter().copied().filter(|file| file.is_hd).collect();
    let hd_complete = !hd.is_empty()
        && match element.kind {
            ElementKind::Digits => {
                (0..=9).all(|digit| hd.iter().any(|file| file.frame_index == Some(digit)))
            }
            ElementKind::Animated => normal.iter().all(|normal_file| {
                hd.iter()
                    .any(|hd_file| hd_file.frame_index == normal_file.frame_index)
            }),
            _ => true,
        };
    let sd_complete = !normal.is_empty()
        && match element.kind {
            ElementKind::Digits => {
                (0..=9).all(|digit| normal.iter().any(|file| file.frame_index == Some(digit)))
            }
            ElementKind::Animated => hd.iter().all(|hd_file| {
                normal
                    .iter()
                    .any(|normal_file| normal_file.frame_index == hd_file.frame_index)
            }),
            _ => true,
        };
    if prefer_hd {
        if hd_complete {
            hd
        } else if !normal.is_empty() {
            normal
        } else {
            hd
        }
    } else if sd_complete {
        normal
    } else if hd_complete {
        hd
    } else if !normal.is_empty() {
        normal
    } else {
        hd
    }
}

pub fn first_image<'a>(skin: &'a ImportedSkin, element: &KnownElement) -> Option<&'a SkinFile> {
    preferred_files(skin, element)
        .into_iter()
        .find(|file| file.is_image())
}

pub fn preview_image<'a>(skin: &'a ImportedSkin, element: &KnownElement) -> Option<&'a SkinFile> {
    preview_files(skin, element)
        .into_iter()
        .find(|file| file.is_image())
}

pub fn digit_file<'a>(
    skin: &'a ImportedSkin,
    element_id: &str,
    digit: u32,
) -> Option<&'a SkinFile> {
    let element = element_by_id(element_id)?;
    preferred_files(skin, element)
        .into_iter()
        .find(|file| file.frame_index == Some(digit))
}

pub fn preview_digit_file<'a>(
    skin: &'a ImportedSkin,
    element_id: &str,
    digit: u32,
) -> Option<&'a SkinFile> {
    let element = element_by_id(element_id)?;
    preview_files(skin, element)
        .into_iter()
        .find(|file| file.frame_index == Some(digit))
}

pub fn selected_count(project: &Project, category: Category) -> usize {
    elements_in(category)
        .filter(|element| {
            project
                .selections
                .get(element.id)
                .and_then(|id| project.source(*id))
                .is_some_and(|source| resolve(source, element).available)
        })
        .count()
}

pub fn total_selected(project: &Project) -> usize {
    Category::ALL
        .into_iter()
        .map(|category| selected_count(project, category))
        .sum()
}

pub fn take_all(project: &mut Project, category: Category, source_id: u64) -> usize {
    let Some(source) = project.source(source_id) else {
        return 0;
    };
    let ids: Vec<&'static str> = elements_in(category)
        .filter(|element| resolve(source, element).available)
        .map(|element| element.id)
        .collect();
    let mut changed = 0;
    for id in ids {
        if project.selections.get(id) != Some(&source_id) {
            changed += 1;
        }
        project.select(id, Some(source_id));
    }
    changed
}

pub fn clear_category(project: &mut Project, category: Category) -> usize {
    let mut count = 0;
    for element in elements_in(category) {
        count += usize::from(project.selections.remove(element.id).is_some());
    }
    count
}

pub fn remove_source(project: &mut Project, category: Category, source_id: u64) -> usize {
    let ids: Vec<String> = elements_in(category)
        .filter(|element| project.selections.get(element.id) == Some(&source_id))
        .map(|element| element.id.to_owned())
        .collect();
    let count = ids.len();
    for id in ids {
        project.selections.remove(&id);
    }
    count
}

pub fn restore_selections(
    project: &mut Project,
    selections: std::collections::BTreeMap<String, u64>,
) {
    project.selections = selections;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin(files: &[&str]) -> ImportedSkin {
        ImportedSkin {
            id: 1,
            generation: 1,
            name: "Test".into(),
            author: None,
            origin: Default::default(),
            root: Default::default(),
            files: files
                .iter()
                .map(|name| crate::core::importer::describe_file(name, name, 1))
                .collect(),
            ini: None,
            warnings: vec![],
        }
    }

    #[test]
    fn resolves_digits_and_hd_as_one_group() {
        let names: Vec<String> = (0..=9)
            .flat_map(|digit| {
                [
                    format!("default-{digit}.png"),
                    format!("default-{digit}@2x.png"),
                ]
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let skin = skin(&names);
        let element = element_by_id("default").unwrap();
        let assets = resolve(&skin, element);
        assert_eq!(assets.files.len(), 20);
        assert!(assets.complete);
        assert!(assets.has_hd);
    }

    #[test]
    fn detects_incomplete_animation() {
        let skin = skin(&["followpoint-0.png", "followpoint-2.png"]);
        let assets = resolve(&skin, element_by_id("followpoint").unwrap());
        assert!(assets.available);
        assert!(!assets.complete);
        assert_eq!(assets.frame_count, 2);
    }

    #[test]
    fn take_all_selects_each_available_group_once() {
        let names: Vec<String> = (0..=9).map(|digit| format!("score-{digit}.png")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut project = Project::default();
        project.sources.push(skin(&names));
        assert_eq!(take_all(&mut project, Category::Numbers, 1), 1);
        assert_eq!(take_all(&mut project, Category::Numbers, 1), 0);
        assert_eq!(project.selections.get("score"), Some(&1));
        assert_eq!(project.selections.len(), 1);
    }

    #[test]
    fn bulk_clear_and_source_removal_preserve_other_categories() {
        let mut project = Project::default();
        project.sources.push(skin(&["hitcircle.png", "cursor.png"]));
        project.select("hitcircle", Some(1));
        project.select("hitcircleoverlay", Some(1));
        project.select("cursor", Some(1));
        let snapshot = project.selections.clone();
        assert_eq!(clear_category(&mut project, Category::Gameplay), 2);
        assert_eq!(project.selections.len(), 1);
        restore_selections(&mut project, snapshot);
        assert_eq!(remove_source(&mut project, Category::Gameplay, 1), 2);
        assert_eq!(
            project.selected_source("cursor").map(|skin| skin.id),
            Some(1)
        );
    }

    #[test]
    fn hd_selection_is_coherent_for_digits_and_animation() {
        let names = [
            "default-0.png",
            "default-0@2x.png",
            "default-1@2x.png",
            "sliderb0.png",
            "sliderb0@2x.png",
            "sliderb1.png",
        ];
        let skin = skin(&names);
        let digits = preferred_files(&skin, element_by_id("default").unwrap());
        assert!(digits.iter().all(|file| !file.is_hd));
        let frames = preferred_files(&skin, element_by_id("sliderb").unwrap());
        assert!(frames.iter().all(|file| !file.is_hd));
    }

    #[test]
    fn preview_prefers_sd_overlay_when_stable_high_resolution_is_off() {
        let skin = skin(&["hitcircleoverlay.png", "hitcircleoverlay@2x.png"]);
        let element = element_by_id("hitcircleoverlay").unwrap();
        let preview = preview_image(&skin, element).unwrap();
        let card = first_image(&skin, element).unwrap();
        assert!(!preview.is_hd);
        assert_eq!(preview.file_name, "hitcircleoverlay.png");
        assert!(card.is_hd);
    }
}
