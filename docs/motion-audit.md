# Опись анимаций Liqlip (v1.2)

> Все `transition` / `animation` / `@keyframes`, переходы Svelte и `requestAnimationFrame` в `src/` на
> коммите `a746fa0` и решение по каждой. Собрано скриптом по стилям, не выборочно. Действующие
> правила и токены — [`design-system.md`](design-system.md) §6. Оверлей диктовки
> (`src/windows/dictation`, `src/lib/overlay`) утверждён владельцем и сюда не входит.

## 1. Правила

| № | Правило | Источник |
|---|---|---|
| 1 | Действие с клавиатуры и то, что повторяется сотни раз в день, не анимируется | [You Don't Need Animations](https://emilkowal.ski/ui/you-dont-need-animations) |
| 2 | Десятки раз в день — убрать или свести к затуханию | [emil-design-eng](https://github.com/emilkowalski/skills/blob/main/skills/emil-design-eng/SKILL.md) |
| 3 | Нажатие: `scale(.97)`, 100–160 мс; цвет — `ease` | [7 Tips, № 1](https://emilkowal.ski/ui/7-practical-animation-tips) |
| 4 | Вход и уход — своя сильная `ease-out`; `ease-in` никогда; до 300 мс | [7 Tips, № 4 и 6](https://emilkowal.ski/ui/7-practical-animation-tips) |
| 5 | Перемещение по экрану — `ease-in-out` | [emil-design-eng](https://github.com/emilkowalski/skills/blob/main/skills/emil-design-eng/SKILL.md) |
| 6 | Поповер растёт из места вызова, не с `scale(0)` | [7 Tips, № 2 и 5](https://emilkowal.ski/ui/7-practical-animation-tips) |
| 7 | Прерываемость: `transition`, не `@keyframes` | [Great Animations](https://emilkowal.ski/ui/great-animations), [Building a toast](https://emilkowal.ski/ui/building-a-toast-component) |
| 8 | Уход быстрее прихода и в ту же сторону | [Hold to delete](https://emilkowal.ski/ui/building-a-hold-to-delete-component), [emil-design-eng](https://github.com/emilkowalski/skills/blob/main/skills/emil-design-eng/SKILL.md) |
| 9 | Следующие подсказки — без задержки и анимации | [7 Tips, № 3](https://emilkowal.ski/ui/7-practical-animation-tips) |
| 10 | Постоянный ход — `linear`; цикл — только пока идёт работа | [remove-animations](https://github.com/emilkowalski/skills/blob/main/skills/remove-animations/SKILL.md) |
| 11 | Только `transform` / `opacity`; быстрый индикатор; `blur` при смене состояний | [Great Animations](https://emilkowal.ski/ui/great-animations), [7 Tips, № 7](https://emilkowal.ski/ui/7-practical-animation-tips) |
| 12 | Reduced motion — мягче, но не ноль | [STANDARDS](https://github.com/emilkowalski/skills/blob/main/skills/review-animations/STANDARDS.md) |
| 13 | Движение при наведении — только для точного указателя | [STANDARDS](https://github.com/emilkowalski/skills/blob/main/skills/review-animations/STANDARDS.md) |
| 14 | Живое значение идёт за рукой, без «красивой» кривой | [STANDARDS](https://github.com/emilkowalski/skills/blob/main/skills/review-animations/STANDARDS.md) |
| 15 | Каскад 30–80 мс, ничего не блокирует; радость — для редких моментов | [emil-design-eng](https://github.com/emilkowalski/skills/blob/main/skills/emil-design-eng/SKILL.md) |

## 2. Стили

«Было»: числа — миллисекунды прежних токенов. «Стало»: имена токенов без `--dur-` / `--ease-`.

| № | Окно | Элемент | Триггер | Частота | Было | Правило | Решение |
|---|---|---|---|---|---|---|---|
| 1 | все окна | app.css `.ico` | наведение | сотни/день | `transform 150 out-soft` | 2 | **убрано** (поворот иконки на 18°, пропом никто не пользовался) |
| 2 | все окна | app.css `.ico` | reduced motion | — | `none` | 12 | **убрано** вместе с поворотом |
| 3 | все окна | app.css `.pop-select` | выбор | десятки/день | `pop-select 170ms out-soft` | 1 | **убрано** (класс и keyframes) |
| 4 | все окна | app.css `*, *::before, *::after` | reduced motion | — | `0.01ms !important` | 12 | остаётся: keyframes схлопнуты |
| 5 | все окна | app.css `*, *::before, *::after` | reduced motion | — | `1 !important` | 12 | остаётся |
| 6 | все окна | app.css `*, *::before, *::after` | reduced motion | — | `0.01ms !important` | 12 | гасило и затухания → теперь оставлены `opacity` и цвет, убрано движение |
| 7 | общее | Button `.btn` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft, opacity 150 out-soft` | 3 | `tr-control` |
| 8 | общее | Button `.btn__spin` | загрузка | пока идёт работа | `btn-spin 0.8s linear infinite` | 4 · 11 | общий `.spin` 700 мс + появление с `blur(2px)` |
| 9 | общее | Dropdown `.dd-trigger` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 10 | общее | Dropdown `.dd-trigger__chev` | открытие списка | иногда | `transform 200 out-soft` | 5 | `transform move ease-in-out` |
| 11 | общее | Dropdown `.dd-content` | клик по полю | иногда | `dd-in 200 out-soft` | 4 · 6 · 7 | `opacity pop ease-out, transform pop ease-out` |
| 12 | общее | SearchField `.field` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 13 | общее | SearchField `.field__clear` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 14 | общее | SegmentedControl `.seg__thumb--armed` | выбор сегмента | иногда | `transform 240 240, width 240 240` | 5 · 7 | `transform move ease-in-out, width move ease-in-out` |
| 15 | общее | SegmentedControl `.seg__opt` | выбор сегмента | иногда | `color 200 out-soft` | 3 | `tr-control` |
| 16 | общее | Skeleton `.skeleton` | ожидание | пока идёт работа | `skeleton-pulse 1.4s in-out infinite` | 10 | `pulse pulse ease-in-out infinite` |
| 17 | общее | Skeleton `.skeleton` | reduced motion | — | `none` | 12 | общее правило |
| 18 | общее | Toast `.toast` | итог действия | иногда | `toast-in 250 out-soft` | 4 · 7 · 8 | + выход `drift` 140 мс (раньше исчезал рывком) |
| 19 | общее | Toast `.toast__action, .toast__close` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 20 | общее | Toggle `.toggle` | переключение | иногда | `background-color 200 out-soft` | 3 | `tr-control` |
| 21 | общее | Toggle `.toggle__knob` | переключение | иногда | `transform 200 liquid` | 5 · 7 | `transform move ease-in-out, scale press ease-out` |
| 22 | общее | Toggle `.toggle--anim[data-on="true"] .toggle__knob` | переключение | иногда | `knob-on 200 out-soft` | 7 | **убрано**: keyframes начинались заново при быстром повторе |
| 23 | общее | Toggle `.toggle--anim[data-on="false"] .toggle__knob` | переключение | иногда | `knob-off 200 out-soft` | 7 | **убрано**, см. выше |
| 24 | редактор, оверлей | Cheatsheet `.cs` | клавиша ? | редко | `cs-fade 200 out-soft` | 1 · 4 | `opacity modal ease-out` |
| 25 | редактор, оверлей | Cheatsheet `.cs__card` | клавиша ? | редко | `cs-in 250 liquid` | 1 · 6 | `transform modal ease-out` |
| 26 | редактор, оверлей | ColorPopover `.pop` | клик по «+» | иногда | `pop-in 200 liquid` | 4 · 6 | растёт из своей кнопки |
| 27 | редактор, оверлей | ColorPopover `.pop--above` | то же, вверх | иногда | `pop-in-up` | 6 | `transform-origin: 16px 100%` |
| 28 | редактор, оверлей | ColorPopover `.pop` | reduced motion | — | `none` | 12 | общее правило |
| 29 | редактор, оверлей | ColorPopover `.sw` | наведение, нажатие | иногда | `transform 150 out-soft` | 3 · 13 | `transform press ease-out, scale press ease-out` |
| 30 | редактор, оверлей | ColorPopover `.custom__icon` | наведение, нажатие | десятки/день | `background-color 150 out-soft` | 3 | `tr-control` |
| 31 | редактор, оверлей | PropsBar `.pb__btn` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 32 | редактор, оверлей | PropsBar `.pb__chip` | наведение, выбор | десятки/день | `transform 150 liquid` | 2 · 13 | наведение 1.35 → 1.15, без пружины |
| 33 | редактор, оверлей | PropsBar `.pb__chip` | reduced motion | — | `none` | 12 | общее правило |
| 34 | редактор, оверлей | PropsBar `.pb__text` | наведение, нажатие | десятки/день | `background-color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 35 | редактор, оверлей | Tip `.tip` | уход курсора | десятки/день | `opacity 150 out-soft, transform 150 out-soft` | 8 · 9 | исчезает сразу |
| 36 | редактор, оверлей | Tip `:hover > .tip` | наведение | десятки/день | `450ms` | 9 | 450 мс — только у первой подсказки, следующие мгновенно |
| 37 | редактор, оверлей | Tip `:active > .tip` | нажатие | десятки/день | `0ms` | 9 | прячется сразу |
| 38 | редактор, оверлей | Tip `.tip` | reduced motion | — | `none` | 12 | общее правило |
| 39 | редактор, оверлей | Toolbar `.tb__btn` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 40 | съёмка | FrameChrome `.handle::after` | наведение на ручку | десятки/день | `transform 150 out-soft` | 3 · 13 | `transform press ease-out` |
| 41 | съёмка | FrameChrome `.chip` | жест рисования | десятки/день | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 42 | съёмка | HintBar `.hints` | начало рисования | десятки/день | `opacity 200 out-soft` | 8 | `opacity press ease` |
| 43 | съёмка | Notice `.confirm` | ошибка, «цвет скопирован» | иногда | `notice-in 250 liquid` | 4 · 7 · 8 | + выход `drift` вверх |
| 44 | съёмка | Panel `.panel` | жест рисования | десятки/день | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 45 | съёмка | Panel `.act` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 46 | редактор | EditorWindow `.bar__tools` | смена инструмента | иногда | `opacity 200 out-soft` | 3 | `opacity press ease` |
| 47 | редактор | EditorWindow `.act` | наведение, нажатие | десятки/день | `background-color 150 out-soft, transform 150 out-soft, opacity 150 out-soft` | 3 | `tr-control` |
| 48 | редактор | UnsavedDialog `.dlg[open]` | закрытие без сохранения | редко | `dlg-in 250 liquid` | 4 · 7 | общий `dialog.modal` 240 / 140 мс |
| 49 | HUD | Hud `.hud` | событие | иногда | `hud-in 190ms liquid` | 4 · 7 | `opacity notice ease-out, transform notice ease-out` |
| 50 | HUD | Hud `.hud` | конец показа | иногда | `opacity 170ms out-soft, transform 170ms out-soft` | 8 | выход `--dur-exit` туда, откуда пришёл |
| 51 | HUD | Hud `.hud__digit` | тик отсчёта | редко | `digit-in 220ms liquid` | 4 | `transform notice ease-liquid` |
| 52 | шелф | CardActions `.actions` | наведение, стрелки | сотни/день | `actions-in 150 out-soft` | 1 · 2 | **убрано** |
| 53 | шелф | CardActions `.actions button` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 54 | шелф | CardShell `.card` | наведение, стрелки | сотни/день | `background-color 150 out-soft, box-shadow 150 out-soft, opacity 150 out-soft` | 1 · 2 | **убрано** |
| 55 | шелф | CardShell `.card__mark` | Ctrl, выбор | сотни/день | `pop-select 170ms out-soft` | 1 | **убрано** |
| 56 | шелф | Footer `.status__btn` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 57 | шелф | Footer `.status__dot` | сбор очереди | пока идёт работа | `collect-pulse 1.6s in-out infinite` | 10 | **убрано**: бесконечная пульсация, точка статична |
| 58 | шелф | Grid `.tile` | стрелки | сотни/день | `transform 150 out-soft` | 1 | **убрано**: подъём 2 px мгновенный |
| 59 | шелф | Grid `.plaque` | новая запись | иногда | `plaque-in 200 out-soft` | 4 · 7 | `opacity notice ease-out, transform notice ease-out, scale press ease-out, background-color press ease` |
| 60 | шелф | Grid `.plaque` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `opacity notice ease-out, transform notice ease-out, scale press ease-out, background-color press ease` |
| 61 | шелф | Picker `.panel` | закрытие | сотни/день | `transform 200 in-out, opacity 200 out-soft` | 1 · 8 | **убрано** для Alt+V; выезд у края — 140 мс |
| 62 | шелф | Picker `.stage--open[data-edge] .panel` | открытие у края | сотни/день | `transform 250 out-soft, opacity 150 out-soft` | 1 · 4 | **убрано** для Alt+V; выезд у края — 240 мс `--ease-drawer` |
| 63 | шелф | Picker `.stage--open[data-edge="center"] .panel` | Alt+V | сотни/день | `transform 250 liquid, opacity 200 out-soft` | 1 | **убрано**: панель появляется сразу |
| 64 | шелф | Picker `.banner` | пауза записи | иногда | `banner-in 200 out-soft` | 4 · 7 | `.reveal` |
| 65 | шелф | Picker `.banner__btn` | наведение, нажатие | десятки/день | `background-color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 66 | шелф | Pills `.pill` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft, opacity 150 out-soft` | 3 | `tr-control` |
| 67 | шелф | SearchBar `.chip` | набор токена | сотни/день | `pop-select 170ms out-soft` | 1 | **убрано** |
| 68 | шелф | SearchBar `.chip__x` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 69 | шелф | SearchBar `.hdrbtn` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 70 | шелф | SearchBar `.suggest` | набор в поиске | сотни/день | `suggest-in 200 out-soft` | 1 | **убрано** |
| 71 | шелф | ActionsMenu `.search__back` | наведение, нажатие | десятки/день | `background-color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 72 | шелф | ImageStage `img` | колесо | десятки/день | `transform 90ms out-soft` | 14 | `transform live ease-out` |
| 73 | шелф | ImageStage `.stage--dragging img` | перетаскивание | десятки/день | `none` | 14 | остаётся: 1:1 за курсором |
| 74 | шелф | ImageStage `.zoom button` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 75 | шелф | QuickLook `.chip` | наведение, нажатие | десятки/день | `background-color 150 out-soft` | 3 | `tr-control` |
| 76 | шелф | SnippetSheet `.name` | наведение, нажатие | десятки/день | `background-color 150 out-soft` | 3 | `tr-control` |
| 77 | шелф | SnippetSheet `.chip` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 78 | шелф | StackPopover `.row__x` | наведение, нажатие | десятки/день | `opacity 150 out-soft, background-color 150 out-soft` | 3 | `tr-control` |
| 79 | шелф | StackPopover `.sep` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 80 | шелф | LayerHeader `.head__close` | наведение, нажатие | десятки/день | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 81 | шелф | LayerItem `.item__switch` | наведение, нажатие | десятки/день | `background-color 150 out-soft` | 3 | `tr-control` |
| 82 | шелф | LayerItem `.item__knob` | переключение в меню | иногда | `transform 200 240` | 5 | `transform move ease-in-out` |
| 83 | шелф | LayerSurface `.scrim--dim` | открытие диалога | десятки/день | `fade-in 200 out-soft` | 1 · 4 | `opacity modal ease-out` |
| 84 | шелф | LayerSurface `.layer--placed` | ⋯, ПКМ, Ctrl+K | сотни/день | `layer-in 200 out-soft` | 1 · 4 · 6 · 7 | `.layer`: из точки нажатия, 160 мс; с клавиатуры — сразу |
| 85 | шелф | LayerSurface `.layer--dock-end.layer--placed, .layer--dock-start.layer--placed` | «Очередь» | десятки/день | `layer-up` | 1 · 6 | из своего угла |
| 86 | шелф | LayerSurface `.layer--sheet` | просмотр | сотни/день | `sheet-in` | 1 · 4 | keyframes → переход; лист встаёт на место панели — только `opacity`; Space — сразу |
| 87 | шелф | LayerSurface `.layer--sheet` | просмотр | сотни/день | `250` | 1 | `--dur-pop` |
| 88 | шелф | LayerSurface `.layer--sheet` | просмотр | сотни/день | `liquid` | 4 | `--ease-out` |
| 89 | шелф | LayerSurface `.layer--dialog` | подтверждение | иногда | `dialog-in` | 1 · 7 | keyframes → переход |
| 90 | шелф | LayerSurface `.layer--dialog` | подтверждение | иногда | `250` | 4 | `--dur-modal` |
| 91 | шелф | LayerSurface `.layer--dialog` | подтверждение | иногда | `liquid` | 4 | `--ease-out` |
| 92 | пин | Pin `.pic` | Ctrl+колесо | иногда | `opacity 150 out-soft` | 14 | `opacity live linear` |
| 93 | пин | Pin `.pic img` | картинка загрузилась | иногда | `opacity 200 out-soft` | 3 | `opacity press ease` |
| 94 | пин | Pin `.pic__skeleton, .skeleton` | ожидание | пока идёт работа | `pulse 1.4s in-out infinite` | 10 | `pulse pulse ease-in-out infinite` |
| 95 | пин | Pin `.close` | наведение, нажатие | иногда | `opacity 150 out-soft, background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 96 | пин | Pin `.badge` | колесо | иногда | `fade-in 150 out-soft` | 7 · 8 | + выход 140 мс |
| 97 | пин | Pin `.toast` | итог действия | иногда | `fade-in 200 out-soft` | 4 · 8 | + выход 140 мс |
| 98 | пин | Pin `.menu` | ПКМ | иногда | `menu-in 200 out-soft` | 4 · 6 · 7 | растёт из курсора |
| 99 | пин | Pin `.menu__icon` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 100 | настройки | SettingsWindow `.section` | раздел | десятки/день | `section-in 200 out-soft` | 2 | сдвиг убран, осталось затухание |
| 101 | настройки | Fold `.fold__head` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 102 | настройки | Fold `.fold__chev` | раскрытие | редко | `transform 200 out-soft` | 5 | `transform move ease-in-out` |
| 103 | настройки · диктовка | Claude `.key__input` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 104 | настройки · диктовка | Claude `.preset` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 105 | настройки · диктовка | Claude `.area` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 106 | настройки · диктовка | Dictation `.page` | вкладка | иногда | `page-in 200 out-soft` | 2 · 7 | `opacity pop ease-out` |
| 107 | настройки · диктовка | LevelMeter `.meter--on i` | уровень звука | пока идёт работа | `transform 60ms linear` | 14 | `transform live linear` |
| 108 | настройки · диктовка | ModelItem `.more` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 109 | настройки · диктовка | ModelProgress `.bar span` | загрузка модели | пока идёт работа | `transform 250 linear` | 10 | `transform progress linear` |
| 110 | настройки · диктовка | ModelProgress `.bar--check span` | проверка модели | пока идёт работа | `check 1.2s in-out infinite` | 10 | `pulse pulse ease-in-out infinite` |
| 111 | настройки · диктовка | Models `.chip` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 112 | настройки · диктовка | Replacements `.cell` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 113 | настройки · диктовка | ~~Setup `.meter span`~~ | шаг | — | `width 250 out-soft` | 5 · 11 | удалён вместе с мастером (V12-20) |
| 114 | настройки · диктовка | Tabs `.tab` | вкладка | иногда | `background-color 200 out-soft, color 200 out-soft` | 3 · 5 | + скользящий бегунок, как у сегментов |
| 115 | настройки · диктовка | Triggers `.rec, .chip` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 116 | настройки · диктовка | Vocabulary `.chip__x` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 117 | знакомство | ~~Onboarding `.ob__step`~~ | шаг | редко | `background-color 200 out-soft, color 200 out-soft` | 3 | `tr-control` |
| 118 | знакомство | Onboarding `.ob__body` | шаг | редко | `step-in 200 out-soft` | 4 · 15 | каскад со стороны движения (вперёд — справа, назад — слева) |
| 119 | знакомство | Onboarding `.ob__bar span` | шаг | редко | `width 250 out-soft` | 5 · 11 | `width` → `translateX`; раньше не игралась вовсе |
| 120 | настройки | Folders `.folder` | наведение, нажатие | иногда | `background-color 150 out-soft, opacity 150 out-soft` | 3 | `tr-control` |
| 121 | настройки | Folders `.folder__grip` | наведение | иногда | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 122 | настройки | Folders `.folder__tools` | наведение | иногда | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 123 | настройки | Folders `.tool` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 124 | настройки | ImageText `.progress__bar span` | распознавание | пока идёт работа | `width 250 out-soft, opacity 200 out-soft` | 10 · 11 | `width` → `translateX` |
| 125 | настройки | ~~Privacy `.state`~~ | пауза записи | — | `background-color 200 out-soft, color 200 out-soft` | 3 | удалён: состояние — текст строки (V12-20) |
| 126 | настройки | FileName `.chip` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |
| 127 | настройки | Snippets `.item` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 128 | настройки | BodyEditor `.body` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 129 | настройки | Reference `.ref__chev` | раскрытие | редко | `transform 200 out-soft` | 5 | `transform move ease-in-out` |
| 130 | настройки | Reference `.ph` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 131 | настройки | SnippetEditor `.name` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 132 | настройки | SnippetEditor `.caret` | предпросмотр сниппета | пока идёт работа | `caret-blink 1.1s steps(1) infinite` | 10 | `caret-blink pulse steps(1) infinite` |
| 133 | настройки | SnippetEditor `.caret` | reduced motion | — | `none` | 12 | остаётся |
| 134 | настройки | DialogHost `.dlg[open]` | вопрос | редко | `dlg-in 250 liquid` | 4 · 7 · 8 | общий `dialog.modal`: 240 / 140 мс, прерывается |
| 135 | настройки | DialogHost `.dlg[open]::backdrop` | вопрос | редко | `dlg-fade 200 out-soft` | 8 | фон гаснет вместе с окном |
| 136 | настройки | ExeList `.exe__remove` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 137 | настройки | HotkeyRow `.cap` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 138 | настройки | HotkeyRow `.chip` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 139 | настройки | HotkeyRow `.cap__rec` | запись сочетания | пока идёт работа | `rec-pulse 1.4s in-out infinite` | 10 | `pulse pulse ease-in-out infinite` |
| 140 | настройки | HotkeyRow `.tool` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 141 | настройки | ImportProgressBar `.prog__bar span` | импорт | пока идёт работа | `width 250 out-soft` | 10 · 11 | `width` → `translateX` |
| 142 | настройки | ImportProgressBar `.prog__bar--indeterminate span` | импорт без счёта | пока идёт работа | `prog-slide 1.2s in-out infinite` | 10 | `prog-slide pulse ease-in-out infinite` |
| 143 | настройки | PositionPicker `.pos__item` | наведение, нажатие | иногда | `background-color 150 out-soft, box-shadow 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 144 | настройки | PositionPicker `.pos__shelf` | наведение, выбор | редко | `fill 150 out-soft` | 3 | `fill press ease` |
| 145 | настройки | Row `.row__error` | ошибка поля | редко | `err-in 200 out-soft` | 4 · 7 | `.reveal` |
| 146 | настройки | RunningAppsDialog `.dlg[open]` | «Добавить из запущенных» | редко | `dlg-in 250 liquid` | 4 · 7 · 8 | общий `dialog.modal` |
| 147 | настройки | RunningAppsDialog `.app` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 148 | настройки | Sidebar `.item, .hit` | наведение, нажатие | иногда | `background-color 150 out-soft, box-shadow 150 out-soft, color 150 out-soft` | 3 | `tr-control` |
| 149 | настройки | TextInput `.input` | наведение, нажатие | иногда | `background-color 150 out-soft` | 3 | `tr-control` |
| 150 | миниатюры | ShotCard `.card` | перетаскивание наружу | иногда | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 151 | миниатюры | ShotCard `.skeleton` | ожидание | пока идёт работа | `pulse 1.4s in-out infinite` | 10 | `pulse pulse ease-in-out infinite` |
| 152 | миниатюры | ShotCard `.shot` | картинка загрузилась | иногда | `opacity 200 out-soft` | 3 | `opacity press ease` |
| 153 | миниатюры | ShotCard `.veil` | наведение | иногда | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 154 | миниатюры | ShotCard `.tools, .close, .caption` | наведение | иногда | `opacity 150 out-soft` | 3 | `opacity press ease` |
| 155 | миниатюры | ShotCard `.tool, .close` | наведение, нажатие | иногда | `background-color 150 out-soft, color 150 out-soft, transform 150 out-soft, opacity 150 out-soft` | 3 | `tr-control` |
| 156 | миниатюры | ShotCard `.spin` | загрузка | пока идёт работа | `spin 0.9s linear infinite` | 11 | общий `.spin` 900 → 700 мс |
| 157 | миниатюры | ShotCard `.timer__fill` | таймер | пока идёт работа | `transform 100ms linear` | 14 | `transform live linear` |
| 158 | миниатюры | ShotCard `.toast` | итог действия | иногда | `toast-in 200 liquid` | 4 · 7 · 8 | + выход 140 мс |
| 159 | миниатюры | ShotCard `.notice` | ошибка сохранения | редко | `toast-in 200 liquid` | 4 · 7 | `opacity notice ease-out, transform notice ease-out` |
| 160 | миниатюры | ShotCard `.notice__action` | наведение, нажатие | иногда | `background-color 150 out-soft, transform 150 out-soft` | 3 | `tr-control` |

## 3. Переходы Svelte, rAF и таймеры

| Окно | Что | Частота | Было | Решение |
|---|---|---|---|---|
| миниатюры | вход карточки `in:fly` | иногда | 220 мс, `cubicOut`; **первая карточка появлялась рывком** (локальный переход) | `drift` 240 мс, `|global` — первая тоже въезжает |
| миниатюры | уход `out:fly` | иногда | 160 мс; последняя исчезала рывком | `drift` 140 мс, `|global` |
| миниатюры | сдвиг соседей `animate:flip` | иногда | 200 мс, `cubicOut` | 200 мс, `quartInOut` (= `--ease-in-out`) |
| шелф | монтирование → открытая поза (`tick` + layout) | сотни/день | сразу, со вспышкой скелетонов под проявлением | по `Alt+V` панель ждёт карточки, но не дольше 50 мс; у края — выезд сразу |
| шелф | фокус поиска на следующем кадре (rAF) | сотни/день | — | остаётся: не анимация |
| шелф | освобождение строк `RELEASE_MS`, `HIDE_GRACE` | сотни/день | 260 мс | 200 мс |
| шелф | замер сетки и краёв пилюль (rAF) | — | — | остаётся: замер |
| общее | `SegmentedControl` взводит переход на втором кадре (rAF) | — | — | остаётся: без «приезда» бегунка при открытии |
| общее | `scrollFade` (rAF) | — | — | остаётся: замер |
| редактор | отрисовка холста (rAF) | — | — | остаётся: 1:1 за рукой |
| настройки | переход к строке из поиска (таймер) | редко | — | остаётся: ожидание разметки и списков |
| съёмка | лупа, рамка, затемнение; призрак перетаскивания в шелфе | десятки/день | без перехода | остаётся: 1:1 за курсором |

## 4. Добавлено

| Окно | Элемент | Переход |
|---|---|---|
| все окна | app.css `.reveal` | `opacity pop ease-out, transform pop ease-out` |
| все окна | app.css `dialog.modal` | `opacity leave ease-out, transform leave ease-out, display leave allow-discrete, overlay leave allow-discrete` |
| все окна | app.css `dialog.modal[open]` | `modal` |
| все окна | app.css `dialog.modal::backdrop` | `opacity leave ease-out, display leave allow-discrete, overlay leave allow-discrete` |
| все окна | app.css `dialog.modal[open]::backdrop` | `modal` |
| все окна | app.css `.spin` | `spin spin linear infinite` |
| все окна | app.css `*, *::before, *::after, ::backdrop` | `0.01ms !important` |
| все окна | app.css `*, *::before, *::after, ::backdrop` | `1 !important` |
| все окна | app.css `*, *::before, *::after, ::backdrop` | `opacity, color, background-color, fill !important` |
| все окна | app.css `.spin` | `pulse pulse ease-in-out infinite !important` |
| общее | Dropdown `.dd-content[data-state="closed"]` | `min(exit, pop)` |
| редактор, оверлей | Cheatsheet `.cs__close` | `tr-control` |
| редактор, оверлей | Tip `:hover > .tip, :focus-visible > .tip` | `opacity pop ease-out, transform pop ease-out` |
| редактор, оверлей | Tip `:hover > .tip--instant, :active > .tip, [aria-expanded="true"] > .tip` | `none` |
| HUD | Hud `.hud.out` | `exit` |
| шелф | Picker `.stage--slide .panel` | `transform exit ease-out, opacity exit ease-out` |
| шелф | Picker `.stage--slide.stage--open .panel` | `transform notice ease-drawer, opacity press ease-out` |
| шелф | LayerSurface `.layer` | `opacity pop ease-out, transform pop ease-out` |
| настройки · диктовка | ModelItem `.more__chev` | `transform move ease-in-out` |
| настройки · диктовка | Tabs `.thumb` | `transform move ease-in-out` |
| настройки | SettingsWindow `.row[data-spot]`, `.group[data-spot]` — найденная строка | `background-color modal ease` |
| знакомство | Onboarding `.ob__body > *` | `opacity modal ease-out, transform modal ease-out` |
| знакомство | Onboarding `.ob__body > :nth-child(2)` | `calc(modal * 0.15)` |
| знакомство | Onboarding `.ob__body > :nth-child(3)` | `calc(modal * 0.28)` |
| знакомство | Onboarding `.ob__body > :nth-child(n + 4)` | `calc(modal * 0.38)` |

## 5. Чего сознательно нет

- **Анимация удаления карточки.** Удаляют клавишей, десятками подряд; о случившемся говорит тост с
  «Отменить». `animate:flip` к тому же мерил бы все плитки при каждом шаге виртуальной прокрутки.
- **Уход меню и просмотра в шелфе.** Уходящий слой держал бы фокус, а следующая клавиша уже шелфа.
- **Смахивание миниатюр.** Перетаскивание карточки занято: оно отдаёт файл в другое приложение.

## 6. Замеры (браузер на моке, CDP, покадрово)

Время от ввода до последнего изменившегося кадра, мс.

| Сценарий | Было | Стало |
|---|---|---|
| Открыть шелф (`Alt+V`, задержка мока 30–80 мс) | 278 | 59–66 |
| Закрыть шелф | 272 | 12–14 |
| Стрелка: карточка на месте | 157 | в том же кадре |
| Меню действий `Ctrl+K` | 227 | 16–23 |
| Меню по правой кнопке | — (не измерено) | 172 |
| Палитра цветов | 213 | 171 |
| Вторая подсказка | 604 | 2 |
| Закрыть миниатюру | 179 | 159 |
| Шелф у края: открыть / закрыть | — | 255 / 131 |

Прерывание: шелф у края закрыт на 80-й мс и снова открыт через 60 — панель разворачивается с места,
без скачка; тумблер трижды за 180 мс — без перезапуска. Reduced motion — без сдвигов, затухания
остались. CPU ×4: стрелки — в том же кадре, задержки остальных — работа рендера, не анимация.
