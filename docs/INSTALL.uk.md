# Як встановити FluxTuber

Є три способи. Оберіть один.

- **Пакунок для Arch або Artix.** Найпростіше, якщо у вас Arch, Artix, EndeavourOS, Manjaro чи
  схожа система.
- **Docker або Podman.** Підходить для будь-якого Linux, де вже є один із них.
- **Служба на сервері.** Для домашнього сервера чи VPS, де FluxTuber працює для всіх і завжди.

Після встановлення відкрийте <http://127.0.0.1:7878/>. Посилання для OBS: <http://127.0.0.1:7878/overlay>.

## Пакунок для Arch або Artix

Спочатку завантажте репозиторій. Потім:

```sh
git clone https://github.com/YellowHearth1/fluxtuber.git
cd fluxtuber/packaging/arch
makepkg -si
```

`makepkg` сам попросить встановити `rust` (у ньому є `cargo`), якщо його ще немає. Збирання триває
кілька хвилин. Вийде два пакунки, і встановляться обидва: `fluxtuber` (програма, яка малює
оверлей) і `fluxtuber-studio` (вікно налаштувань). На сервері без екрана встановіть лише перший:
`makepkg -s`, потім `sudo pacman -U fluxtuber-0.0.1-1-*.pkg.tar.zst`.

Відкрийте **FluxTuber** у меню програм (або виконайте `fluxtuber-studio`). Вікно саме запускає
`fluxtuber`, якщо він ще не працює. Щоб у редакторі аватарів була кнопка вибору файлів,
встановіть `zenity` (або `kdialog` у KDE); без нього картинки можна просто перетягнути на вікно.

Щоб FluxTuber запускався сам, у вікні на сторінці «Налаштування» поставте позначку
«Запускати FluxTuber, коли я входжу в систему». Це працює в KDE Plasma, GNOME, Xfce, LXQt,
Cinnamon, MATE та інших стільницях, з будь-якою системою запуску (dinit, OpenRC, runit, s6,
systemd). Те саме з термінала: `fluxtuber autostart on`, вимкнути: `fluxtuber autostart off`.

Якщо FluxTuber запущено двічі, друга копія скаже, що порт уже зайнятий. Це не страшно: перша
працює.

## Docker або Podman

Із теки `packaging/container` у репозиторії:

```sh
docker compose up -d --build
```

або

```sh
podman-compose up -d --build
```

Аватари й налаштування лежать у томі `fluxtuber_fluxtuber-data`, тож переживуть оновлення.
Сторінка відкривається лише з цього комп'ютера (`127.0.0.1`). Не прибирайте `127.0.0.1` у
`compose.yaml`: паролів ще немає, і будь-хто, хто відкриє сторінку, зможе змінити всі аватари.

Docker сам запускає контейнер після перезавантаження, якщо служба Docker увімкнена (на Artix із
dinit: `sudo dinitctl enable dockerd`). Podman без systemd цього не робить: після перезавантаження
виконайте `podman start fluxtuber`.

Перемикач «Запускати при вході» в контейнері не показується: там запуском керує Docker чи Podman.

## Служба на сервері

Пакунок також ставить служби для dinit, OpenRC і systemd. Вони запускають FluxTuber від окремого
користувача `fluxtuber` з даними в `/var/lib/fluxtuber`.

```sh
sudo dinitctl enable fluxtuber          # dinit
sudo rc-update add fluxtuber default    # OpenRC
sudo rc-service fluxtuber start
sudo systemctl enable --now fluxtuber   # systemd
```

Служба слухає лише `127.0.0.1:7878`. Відкритий і модерований режими ще не готові, тому зайти на
сторінку керування з іншого комп'ютера можна через SSH:

```sh
ssh -L 7878:127.0.0.1:7878 ваш-сервер
```

і далі <http://127.0.0.1:7878/> у себе.

## Без пакунків

```sh
cargo build --release -p fluxtuber-server
./target/release/fluxtuber
```

## Перенести на інший комп'ютер

У вікні FluxTuber, сторінка «Налаштування», кнопка «Зберегти копію» зберігає один файл
`.fluxtuber-backup` зі списком людей, правилами нагород, адресою Fluxer, усіма аватарами й ефектами
(`http://127.0.0.1:7878/api/backup` дає той самий файл). Паролів і ключів у ньому немає:
Twitch, SyrnykCast і Fluxer на новому комп'ютері під'єднуються заново.

На новому комп'ютері зупиніть FluxTuber і виконайте:

```sh
fluxtuber restore settings.fluxtuber-backup
```

Якщо FluxTuber працює як служба, додайте той самий `--data-dir`, що й у служби. Файли з копії
замінюють однойменні; усе інше лишається.

## Як видалити

1. Вимкніть автозапуск: `fluxtuber autostart off` (або зніміть позначку на сторінці).
2. `sudo pacman -R fluxtuber`, або `docker compose down` у теці `packaging/container`.
3. Ваші аватари лишаються в `~/.local/share/fluxtuber` (у контейнері: у томі
   `fluxtuber_fluxtuber-data`). Видаліть їх, лише якщо вони вам точно не потрібні:
   `rm -r ~/.local/share/fluxtuber` або `docker volume rm fluxtuber_fluxtuber-data`.
