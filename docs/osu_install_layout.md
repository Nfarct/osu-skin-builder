# Структура установки osu!stable (для OSB)

OSB использует пути установки для эталонов `reference_cases.json`, индекса Songs и быстрого доступа к реплеям/скинам. Из cfg читаются только пути и флаги preview. Пароль и другие секреты не читаются и не показываются.

## Эта машина: портативная установка `E:\osu!`

| Путь | Назначение |
| --- | --- |
| `osu!.exe` | Клиент |
| `osu!.cfg` | Общие флаги клиента |
| `osu!.<игрок>.cfg` | Пользовательские настройки: `BeatmapDirectory`, `Skin`, `DimLevel`, графика |
| `Songs\` | Карты (`BeatmapDirectory = Songs`) |
| `Replays\` | `.osr` |
| `Skins\` | Папки скинов + `skin.ini` (`easter`, `MonkoGlassTest`) |
| `Screenshots\` | Появляется после первого F12; сейчас папки ещё нет |
| `Downloads\` | Временные загрузки beatmap-паков |
| `*.db` | Локальные базы клиента (не нужны OSB) |

Несекретные ключи из пользовательского cfg на этой машине:

- `BeatmapDirectory = Songs`
- `Skin = MonkoGlassTest`
- `DimLevel = 100`
- `HighResolution = 0`
- `IgnoreBeatmapSkins = 1`
- `SnakingSliders = 0`
- `ScreenshotFormat = Jpg`

Активный скин лежит в `E:\osu!\Skins\MonkoGlassTest`. Реплеи — в `E:\osu!\Replays`.

## Пример карты

`E:\osu!\Songs\105289 Helblinde - Dead End\Helblinde - Dead End (Cancel) [AR10 Bullshit].osu`

- `AudioFilename: DEAD END.mp3` → тот же каталог, что и `.osu`
- фон из `[Events]`: `Yuno.png`
- MD5: `358f6d3ca1a6ace03757a3165a699b35`
- MD5 считается по точным байтам `.osu`; OSB сверяет реплей по этому хешу

Вторая карта для spinner/slider: `Songs\1129947 positive MAD-crew - Mynarco Addiction\positive MAD-crew - Mynarco Addiction (Astronic) [Fated Despair].osu` — MD5 `f9fa98cbe6b860843ae2cb10004f75f9`, spinner в `256,192` на 442 мс, дальше слайдеры; аудио `audio.mp3`, фон `bg.png`.

Третья: `Songs\1011011 nekodex - new beginnings\nekodex - new beginnings (pishifat) [tutorial].osu` — MD5 `06b536749d5a59536983854be90504ee`, аудио `audio.mp3`, фон `new-beginnings.jpg`.

## Как OSB открывает карты

- Кнопка **«Карта»** открывает `.osu` напрямую из папки сета в `Songs`.
- `.osz` распаковывается в `%APPDATA%\osu-skin-builder\cache\maps\<md5 архива>\`.
- **«Индексировать osu! Songs»** по умолчанию берёт `songs_dir(папка osu!)`.
- Аудио preview читает `AudioFilename` рядом с `.osu`. Фон preview берётся из выбранного скина/настроек, не из storyboard карты.

## Что важно для точного preview

- **Playfield** std: логика 512×384 внутри 640×480; origin `(64, 56)`.
- **CS / AR** из `.osu`. Combo colours — из скина, иначе из карты.
- **HighResolution = 0**: preview берёт 1x текстуры (`registry::preview_files`), `@2x` только fallback.
- **IgnoreBeatmapSkins = 1** не влияет на OSB: preview всегда рисует собранный проект.
- **DimLevel = 100** соответствует полному затемнению фона; в preview это `background_dim`.
- **SnakingSliders = 0**: тело слайдера видно целиком, без вырастания.
- Spinner в режиме «Карта»/«Реплей» ставится в координаты объекта из `.osu`, не в фиксированный центр макета.
- Эталон: F12 в osu! (когда появится `Screenshots\`), затем панель **«Эталон»**.

## Пути в `reference_cases.json`

```json
{
  "difficulty_path": "Songs\\105289 Helblinde - Dead End\\Helblinde - Dead End (Cancel) [AR10 Bullshit].osu",
  "screenshot_path": "dead_end_ar10_14650.png",
  "playfield_rect": [64, 56, 512, 384],
  "time_ms": 42500
}
```

`difficulty_path` ищется относительно корня osu! (настройка **Папка osu!**). `screenshot_path` — относительно файла JSON или `test-assets/`.

## Настройка в OSB

В **Настройки → Папка osu!** укажите корень (`E:\osu!`). Кнопки открывают Songs / Replays / Skins в проводнике. Под путём видны Skin / Dim / HR / Snake из cfg.
