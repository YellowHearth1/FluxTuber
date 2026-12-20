<p align="center">
  <a href="https://standforukraine.com/"><img src="docs/img/support-ukraine.jpeg" alt="Підтримай Україну" width="520"></a>
</p>

<p align="center">
  <b>Україна захищається від повномасштабного вторгнення Росії.</b><br>
  Підтримай Збройні сили України й гуманітарну допомогу через перевірені фонди:<br>
  <a href="https://standforukraine.com/"><b>standforukraine.com</b></a>
</p>

---

<div align="center">

# FluxTuber

[English](README.md) · **Українська**

**Селфхост-програма для PNGTubing: ваш аватар і аватари друзів в OBS, з ефектами, костюмами й нагородами глядачів та інтеграцією з голосовим чатом Fluxer.**

<img alt="Rust 1.88+" src="https://img.shields.io/badge/Rust-1.88%2B-B7410E?style=for-the-badge&logo=rust&logoColor=white">
<img alt="axum web server" src="https://img.shields.io/badge/axum-web%20server-3645FF?style=for-the-badge">
<img alt="Artix | Arch Linux" src="https://img.shields.io/badge/Artix%20%7C%20Arch-Linux-10A0CC?style=for-the-badge&logo=artixlinux&logoColor=white">


<a href="LICENSE"><img alt="Ліцензія: Apache-2.0" src="https://img.shields.io/badge/%D0%BB%D1%96%D1%86%D0%B5%D0%BD%D0%B7%D1%96%D1%8F-Apache--2.0-1E5AA8?style=for-the-badge"></a>
<a href="README.md"><img alt="Інтерфейс: English, Українська" src="https://img.shields.io/badge/%D1%96%D0%BD%D1%82%D0%B5%D1%80%D1%84%D0%B5%D0%B9%D1%81-English%20%C2%B7%20%D0%A3%D0%BA%D1%80%D0%B0%D1%97%D0%BD%D1%81%D1%8C%D0%BA%D0%B0-0057B7?style=for-the-badge"></a>
<img alt="Написано Claude (ШІ)" src="https://img.shields.io/badge/%D0%BD%D0%B0%D0%BF%D0%B8%D1%81%D0%B0%D0%BD%D0%BE-Claude%20(%D0%A8%D0%86)-D97757?style=for-the-badge&logo=claude&logoColor=white">
<img alt="Vibecoded from scratch" src="https://img.shields.io/badge/vibecoded-from%20scratch-8A2BE2?style=for-the-badge">
<a href="https://github.com/YellowHearth1/fluxtuber/pulls"><img alt="PR вітаються" src="https://img.shields.io/badge/PR-%D0%B2%D1%96%D1%82%D0%B0%D1%8E%D1%82%D1%8C%D1%81%D1%8F-2EA44F?style=for-the-badge"></a>

<img alt="Завантаження" src="https://img.shields.io/github/downloads/YellowHearth1/fluxtuber/total?style=flat-square&label=%D0%B7%D0%B0%D0%B2%D0%B0%D0%BD%D1%82%D0%B0%D0%B6%D0%B5%D0%BD%D0%BD%D1%8F">
<img alt="Останній коміт" src="https://img.shields.io/github/last-commit/YellowHearth1/fluxtuber?style=flat-square&label=%D0%BE%D1%81%D1%82%D0%B0%D0%BD%D0%BD%D1%96%D0%B9%20%D0%BA%D0%BE%D0%BC%D1%96%D1%82">
<img alt="Зірки" src="https://img.shields.io/github/stars/YellowHearth1/fluxtuber?style=flat-square&label=%D0%B7%D1%96%D1%80%D0%BA%D0%B8">
<img alt="Issues" src="https://img.shields.io/github/issues/YellowHearth1/fluxtuber?style=flat-square">
<img alt="Розмір" src="https://img.shields.io/github/repo-size/YellowHearth1/fluxtuber?style=flat-square&label=%D1%80%D0%BE%D0%B7%D0%BC%D1%96%D1%80">

</div>

> [!WARNING]
> **Цю програму цілком і повністю написав штучний інтелект.**
> Увесь код і документацію на прохання власника репозиторію написав
> [Claude](https://claude.com/product/claude-code) — велика мовна модель від
> [Anthropic](https://www.anthropic.com). Використані моделі: **Claude Opus 5.5 (claude-opus-5-5)**.
> Код ніхто незалежно не перевіряв і не досліджував на безпеку. Користуйтеся на власний ризик
> і будьте готові до помилок.

> [!NOTE]
> **Хто що зробив.** Код — робота Claude: власник його не писав і не приписує собі.
> Ідея, рішення про те, яким усе має бути і як поводитися, та випробування належать власникові,
> [YellowHearth1](https://github.com/YellowHearth1).
> Ідея спирається й на чужу працю: [Discord Reactive Images](https://reactive.fugi.tech/) від Fugi, [PNGTuber Remix](https://github.com/MudkipWorld/PNGTuber-Remix) від MudkipWorld і [RahiTuber](https://github.com/ThomasR95/rahituber) від Rahisaurus. Дякую!

> [!CAUTION]
> **Це експериментальний проєкт.** Ним опікується людина, яка не розбирається в програмуванні
> й не може перевірити код, читаючи його, — лише випробувавши програму. Від версії до версії
> щось може зламатися, змінитися чи зникнути (поточна версія — 0.0.1). Жодних гарантій
> немає; див. [LICENSE](LICENSE).
> Стадія — **альфа**. Проєкт лишатиметься в ній, доки власник не вивчить мови, якими написано
> код, або доки спільнота розробників не перевірить і не вдосконалить його.

FluxTuber — селфхост-програма для PNGTubing. Вона працює на вашому комп'ютері чи сервері й показує
аватари на стримі через джерело «Браузер» в OBS: ваш і друзів, з ефектами, костюмами й нагородами
глядачів. Вона підтримує [Fluxer](https://fluxer.app/): люди з вашого голосового каналу Fluxer
з'являються на стримі та підстрибують, коли говорять. Спільні кімнати між серверами, зокрема
прямі з'єднання peer-to-peer, ще в роботі.

> [!IMPORTANT]
> Версія 0.0.1 — альфа. Вона працює з пробними імітаціями Fluxer, Twitch і SyrnykCast, а зі
> справжніми сервісами її ще не випробовували. Що перевірено, а що ні:
> [docs/STATUS.md](docs/STATUS.md) (англійською).

## Що вже працює

- Власний формат файлу аватара `.fluxtuber`: два або чотири малюнки чи аватар із багатьох деталей
  ([опис формату](docs/FORMAT.md)).
- Сторінка керування українською та англійською: додайте друзів за Fluxer ID, дайте їм аватар,
  покажіть чи сховайте, завантажте файли аватарів, перевірте все пробними кнопками «тримайте,
  ніби говорить».
- Імпорт аватарів із PNGTuber Remix (`.pngRemix`) і RahiTuber (файл `.xml` разом з його
  картинками) кнопкою **Імпортувати аватар**. Сторінка скаже, що не вдалося перенести.
- **Прибрати тло** (хромакей) для будь-якого аватара, у вікні або на сторінці керування (там
  ще можна натиснути на тло на картинці): виберіть колір, порухайте повзунки, збережіть. Працює
  із зеленим тлом у тінях і з білим папером.
- **Нагороди глядачів** із Twitch і SyrnykCast: правило «нагорода → ефект → кому» (комусь
  одному, усім або тому, чиє ім'я глядач напише). Ефекти: трусити, покрутити, стрибок, збільшити,
  сердечка, помідор, бонк молотком, погладити. Є пауза для кожного правила, обмеження на
  кількість ефектів, кнопка «Зупинити всі ефекти» і список останніх нагород. Twitch підключається
  кодом з телефона, SyrnykCast схвалюється в панелі автора. Перевірено на імітаціях обох
  сервісів, живого випробування ще не було.
- Оверлей для OBS: підстрибування, затемнення, кліпання, погойдування.
- **Редактор аватарів** для новачків: оберіть 2–6 цілих картинок або шари на все полотно (тіло, рот,
  очі, волосся, що гойдається), подивіться, як виглядатиме, збережіть у FluxTuber або завантажте
  одним файлом для друзів.
- **Голос із Fluxer**: бот іде за вами в голосовий канал, а оверлей показує, хто говорить.
- **Вікно налаштувань** (`fluxtuber-studio`, Rust + iced) українською та англійською, з простим
  покроковим режимом для новачків і ручним режимом: бот Fluxer, друзі й аватари, посилання для OBS,
  нагороди та інструкція з малювання. Редактор правил і редактор аватарів поки що відкриваються в
  браузері.
- Два аватари-приклади, щоб побачити роботу ще до того, як щось намалюєте.
- Встановлення пакунком для Arch і Artix, у Docker або Podman, служби для dinit, OpenRC і systemd
  і позначка «Запускати FluxTuber, коли я входжу в систему» на сторінці керування.

## Спробувати

Прості покрокові інструкції: як намалювати аватар, як підключити OBS і нагороди глядачів:
[інструкції](docs/guide/README.uk.md).

Як встановити пакунком для Arch чи Artix, у Docker або Podman: [інструкція](docs/INSTALL.uk.md).
Найшвидше з вихідного коду:

```sh
cargo run --release -p fluxtuber-server
```

Відкрийте <http://127.0.0.1:7878/>, натисніть **Додати приклад**, скопіюйте посилання для OBS у
джерело «Браузер» (1920 × 1080) і затисніть пробну кнопку.

## Наскільки це легко

Виміряно 17 грудня 2026 на 4-ядерному процесорі 2,3 ГГц, збірки release:

| Що | Пам'ять | Процесор |
|---|---|---|
| Сервер `fluxtuber` у спокої | 8–10 МБ | 0 % |
| Сервер, двоє говорять і замовкають двічі на секунду | 10 МБ | 0,3 % одного ядра |
| Вікно налаштувань відкрите й перевіряє сервер кожні 3 с | 21 МБ | 0,1 % |
| Вікно з редактором аватарів і картинками 1080 × 1080 | 23 МБ | 0 % у спокої |
| Оверлей, аватар із 2–4 картинок у спокої | 2 МБ JavaScript | 0,1 % потоку сторінки |
| Оверлей, аватар із частин, що гойдаються | 2 МБ JavaScript | 3–5 % потоку сторінки |

Оверлей малює новий кадр лише тоді, коли аватар змінюється, тож друзі, які мовчать, майже нічого
не коштують. Частини, що гойдаються, рухаються щокадру; OBS обмежує це частотою кадрів етеру.

## Плани

Відкриті сервери й сервери з модерацією для спільнот, кілька серверів Fluxer одночасно, вбудований
редактор аватарів і AppImage. Подробиці:
[вимоги](docs/REQUIREMENTS.md), [архітектура](docs/ARCHITECTURE.md) (англійською).

## Подяки

- [PNGTuber Remix](https://github.com/MudkipWorld/PNGTuber-Remix) від MudkipWorld і
  [RahiTuber](https://rahisaurus.itch.io/rahituber) від Rahisaurus (Tom Rule): FluxTuber читає
  їхні файли аватарів. Код читання написано з нуля; коду, картинок і файлів-прикладів цих програм
  у FluxTuber немає, а їхні автори не мають стосунку до FluxTuber і не схвалювали його.
- [Discord Reactive Images](https://reactive.fugi.tech/) від Fugi — подяка в примітці вище.
- OBS-оверлей містить браузерний клієнт [LiveKit](https://github.com/livekit/client-sdk-js)
  (Apache-2.0) разом із вбудованими в нього бібліотеками; вікно налаштувань використовує виправлену
  копію модуля програмного малювання [iced](https://github.com/iced-rs/iced) (MIT).

Ліцензії всіх них: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Ліцензія самого FluxTuber:
[Apache-2.0](LICENSE).
