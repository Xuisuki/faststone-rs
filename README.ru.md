<p align="center">
  <img src="assets/readme/hero.png" width="100%" alt="FastStoneRS — Photo Resizer, Image Viewer и Capture">
</p>

<h1 align="center">FastStone, переписанный на 64-битном Rust</h1>

<p align="center">
  FastStoneRS переносит привычные Photo Resizer, Image Viewer и Capture на современные Windows и macOS.<br>
  Сжимайте сотни тысяч фотографий без утечек памяти и фризов, мгновенно просматривайте снимки и снимайте области с 4× пиксельной лупой.
</p>

<p align="center">
  <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/FastStoneRS-Setup-x64-0.1.0.exe"><img src="assets/readme/download-windows.svg" width="248" alt="Скачать FastStoneRS 0.1.0 для Windows (EXE)"></a>
  &nbsp;
  <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/faststone-rs-macos-arm64.tar.gz"><img src="assets/readme/download-macos.svg" width="248" alt="Скачать FastStoneRS 0.1.0 для macOS"></a><br>
  <sub>v0.1.0 · Windows 10/11 x64 и macOS (Apple Silicon и Intel)</sub>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases">Релизы</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/FastStoneRS-Portable-x64.zip">Portable ZIP</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/SHA256SUMS">SHA-256</a>
</p>

## Установка

Выберите свою платформу. Все три настольных приложения (`FSResizer`, `FSViewer`, `FSCapture`) и консольная утилита (`faststone-cli`) используют общее нативное ядро Rust без .NET, Electron или внешних рантаймов.

### Windows (x64)

Запустите [установщик Windows](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/FastStoneRS-Setup-x64-0.1.0.exe) (мастер на русском и английском). При установке можно выбрать нужные компоненты, создать ярлыки на рабочем столе, зарегистрировать **FSViewer** как просмотрщик изображений по умолчанию (в ветке `HKCU`, права администратора не требуются) и включить автозапуск виджета **FSCapture**.

Нужна портативная версия? Распакуйте [Portable ZIP](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/FastStoneRS-Portable-x64.zip) в любую папку и запускайте `FSResizer.exe`, `FSViewer.exe` или `FSCapture.exe` напрямую.

### macOS (Apple Silicon и Intel)

Скачайте [faststone-rs-macos-arm64.tar.gz](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/faststone-rs-macos-arm64.tar.gz) (Apple Silicon M1–M4) или [faststone-rs-macos-x64.tar.gz](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/faststone-rs-macos-x64.tar.gz) (Intel), распакуйте архив и перетащите `.app`-приложения в `/Applications`.

> [!IMPORTANT]
> Релизные сборки не подписаны коммерческим сертификатом (нет Windows Authenticode и Apple Developer ID нотаризации). Windows SmartScreen или macOS Gatekeeper могут показать предупреждение при первом запуске. Перед открытием сверьте контрольную сумму или соберите проект из исходников ниже.

<details>
<summary>Проверка контрольной суммы (SHA-256)</summary>

В **Windows (PowerShell)**:

```powershell
Get-FileHash FastStoneRS-Setup-x64-0.1.0.exe -Algorithm SHA256
```

В **macOS (Терминал)**:

```sh
shasum -a 256 faststone-rs-macos-arm64.tar.gz
```

Сравните хэш со значением в файле [SHA256SUMS](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.0/SHA256SUMS) того же релиза. Если суммы не совпадают — удалите файл.

</details>

<details>
<summary>Разрешение «Запись экрана» на macOS для FSCapture</summary>

Для захвата экрана и окон на macOS необходимо выдать доступ в **Системные настройки → Конфиденциальность и безопасность → Запись экрана**. Если разрешение ещё не выдано, `FSCapture` покажет окно с кнопкой быстрого перехода в этот раздел настроек.

</details>

## Быстрый старт

1. **Пакетное сжатие и ресайз (`FSResizer`).** Откройте `FSResizer`, выберите или перетащите папки в список, укажите формат (**JPEG MozJPEG**, **WebP SIMD**, **PNG OxiPNG**, **AVIF**, TIFF, BMP, GIF), при необходимости включите **Доп. опции** (размер, поворот, обрезка, водяной знак, коррекция), нажмите **До / После** для проверки веса и качества и запустите **Конвертировать**.
2. **Просмотр фото по умолчанию (`FSViewer`).** Откройте любое изображение через `FSViewer`. Колесо мыши листает папку, `Ctrl/Cmd + колесо` меняет масштаб, зажатие ЛКМ в любой точке включает мгновенную **лупу 1:1 (100%)**, наведение на 4 края экрана открывает ленту миниатюр, инструменты, EXIF/гистограмму и навигацию, `Enter` переводит в браузер папок, `Esc` закрывает окно.
3. **Скриншоты и аннотации (`FSCapture`).** Запустите `FSCapture` — откроется компактный плавающий виджет поверх окон. Выберите **Активное окно**, **Прямоугольную область** (живое перекрестие на весь экран + 4× пиксельная лупа), **Лассо**, **Весь экран** или **Скролл**, затем добавьте стрелки, нумерацию шагов, размытие или мозаику и скопируйте в буфер обмена или сохраните.

## Возможности

- **Работа с огромными объёмами без лагов.** Потоковый обход каталогов (`jwalk`), ограниченные каналы (backpressure), жёсткий лимит RAM на активные растры и настройка потоков (`ядра - 1` по умолчанию) не дают системе зависать даже на 50 000+ фотографий.
- **Современные кодеки сжатия.** Встроенные **MozJPEG** (trellis quantization, progressive, оптимизация Хаффмана, субдискретизация 4:4:4/4:2:2/4:2:0), **ZenWebP** (SIMD lossy/lossless и целевой размер в КБ), **OxiPNG** (с опцией Zopfli), **ravif** (AVIF) и декодирование JPEG XL (`jxl-oxide`).
- **Переименование без потерь.** Вкладка **Пакетное переименование** переименовывает и копирует файлы побайтово без повторного пережатия с шаблонами (`{name}`, `{num:04}`, `{date}`, `{w}`, `{h}`) и поиском/заменой.
- **Продолжение после сбоя.** Встроенный транзакционный журнал `redb` запоминает обработанные файлы по пути, размеру, дате и хэшу пресета; запись выполняется атомарно (`временный файл → переименование`).
- **Точная цветопередача.** Политика `KeepIccOnly` по умолчанию удаляет EXIF и GPS, но сохраняет ICC-профили Display P3 / AdobeRGB.
- **Темы и языки на лету.** Переключение **Классическая (FastStone)**, **Серебристо-синяя** и **Тёмная**, а также **RU / EN** без перезапуска.

## Архитектура и надёжность

FastStoneRS не изменяет исходные файлы при пакетной обработке. Каждый выходной файл сначала записывается во временный файл и затем атомарно переименовывается — сбой питания не оставит битых картинок.

> [!WARNING]
> Если включить **Перезаписывать** и указать выходную папку, совпадающую с исходной, существующие файлы того же формата будут перезаписаны. Для пакетной обработки используйте отдельную выходную папку.

**Контроль памяти.** Перед декодированием каждого файла воркер получает квоту у `MemoryBudget`. Если в очередь попадут тяжёлые 50-мегапиксельные TIFF или PNG, параллелизм автоматически подстроится под заданный лимит RAM (по умолчанию 2 048 МБ).

**Кэш миниатюр.** `FSViewer` генерирует миниатюры в фоновом пуле потоков и сохраняет их в локальный кэш `redb` в системной папке кэша ОС, чтобы папки на десятки тысяч фото прокручивались плавно.

## Частые вопросы

<details>
<summary>Чем FastStoneRS отличается от оригинального FastStone?</summary>

Оригинальный FastStone — закрытое 32-битное Win32-приложение на Delphi, доступное только под Windows. FastStoneRS — открытая clean-room реализация на 64-битном Rust с привычной логикой работы, но с поддержкой macOS, современными кодеками (MozJPEG, WebP, OxiPNG, AVIF, чтение JXL), SIMD-ресайзом (`fast_image_resize`), жёстким лимитом RAM и отказоустойчивым журналом `redb`.

</details>

<details>
<summary>Что будет, если прервать сжатие на 100 000 файлах?</summary>

Оставьте включённым **Журнал продолжения redb** в **Доп. опции → CPU/RAM**. При повторном запуске уже готовые файлы будут автоматически пропущены, а обработка продолжится с места остановки.

</details>

<details>
<summary>Как сделать FSViewer просмотрщиком по умолчанию в Windows?</summary>

Отметьте галочку **Зарегистрировать FSViewer как системный просмотрщик фото** при установке, либо выберите **Настройки → Сделать просмотрщиком по умолчанию…** внутри `FSViewer`. Ассоциации прописываются в `HKCU\Software\Classes` (без прав администратора).

</details>

<details>
<summary>Можно ли запускать сжатие из консоли или на сервере?</summary>

Да. `faststone-cli` использует тот же движок `core-pipeline` и те же TOML-пресеты:

```sh
faststone-cli compress ./photos -o ./compressed --format webp --quality 80 --resize-long 1920 --checkpoint ./resume.redb
faststone-cli bench --count 60 --width 1920 --height 1080 --format jpeg
```

</details>

## Из чего собран FastStoneRS

**Rust** отвечает за всё: кодеки (`mozjpeg-rs`, `zenwebp`, `oxipng`, `ravif`, `jxl-oxide`, `image`), SIMD-ресемплинг (`fast_image_resize`), многопоточный конвейер (`jwalk`, `crossbeam-channel`, `rayon`), встроенную БД (`redb`), захват экрана (`xcap`, `arboard`, `global-hotkey`) и GPU-интерфейс (`eframe` / `egui`). **Inno Setup 6** собирает установщик под Windows.

## Сборка из исходников

Установите стабильный Rust через [rustup](https://rustup.rs/) и выполните в корне репозитория:

```sh
cargo test --workspace
cargo build --release --bins
```

Готовые бинарники появятся в `target/release/`: `fsresizer`, `fsviewer`, `fscapture` и `faststone-cli`.

<details>
<summary>Структура проекта и упаковка релизов</summary>

| Путь | Назначение |
| --- | --- |
| [crates/core-codecs](crates/core-codecs) | JPEG (MozJPEG), WebP (ZenWebP), PNG (OxiPNG), AVIF, декод JXL, EXIF/ICC |
| [crates/core-pipeline](crates/core-pipeline) | Потоковый движок, `MemoryBudget`, SIMD-ресайз, журнал `redb`, lossless-переименование |
| [crates/core-capture](crates/core-capture) | Захват экрана/окон, вертикальная сшивка скролла, буфер обмена, глобальные хоткеи |
| [crates/core-editor](crates/core-editor) | Редактор аннотаций (стрелки, фигуры, мозаика, размытие, шаги, текст, Undo/Redo) |
| [crates/app-gui](crates/app-gui) | Классический Win32 UI на `egui` и 3 бинарника: `fsresizer`, `fsviewer`, `fscapture` |
| [crates/app-cli](crates/app-cli) | Консольный движок (`compress`, `capture`, `stitch`, `bench`) |
| [installer/windows/FastStoneRS.iss](installer/windows/FastStoneRS.iss) | Скрипт установщика Inno Setup 6 под Windows x64 (RU/EN, ассоциации `HKCU`, ярлыки) |
| [.github/workflows/release.yml](.github/workflows/release.yml) | CI-тесты, вшивка `.ico` (`rcedit`), сборка Windows-установщика и macOS `.app` |

</details>

## Авторы

[**@Xuisuki**](https://github.com/Xuisuki) — автор и мейнтейнер FastStoneRS.

## Лицензия

FastStoneRS распространяется по лицензии [MIT](LICENSE).
